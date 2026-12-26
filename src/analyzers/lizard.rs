use super::{AnalysisError as Error, Runner, Tools, checked, source};
use crate::domain::Range;
use std::{collections::BTreeMap, path::Path};

pub use crate::domain::Function;
pub fn analyze(
    runner: &dyn Runner,
    tools: &Tools,
    cwd: &Path,
    names: &[&str],
) -> Result<Vec<Function>, Error> {
    Ok(detailed(runner, tools, cwd, names)?
        .into_iter()
        .map(|(row, _)| row)
        .collect())
}

pub(crate) fn detailed(
    runner: &dyn Runner,
    tools: &Tools,
    cwd: &Path,
    names: &[&str],
) -> Result<Vec<(Function, String)>, Error> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    for name in names {
        if source(cwd, name)?.contains(concat!("#lizard", " forgive")) {
            return Err(Error::Suppression);
        }
    }
    let mut args = vec!["-I", "-B", "-m", "lizard", "--csv", "--no-gitignore"];
    args.extend_from_slice(names);
    let data = checked(runner.run(&tools.python, &args, cwd)?)?;
    records(&data, cwd, names)
}

pub fn decode(data: &[u8], cwd: &Path, names: &[&str]) -> Result<Vec<Function>, Error> {
    Ok(records(data, cwd, names)?
        .into_iter()
        .map(|(row, _)| row)
        .collect())
}
fn records(data: &[u8], cwd: &Path, names: &[&str]) -> Result<Vec<(Function, String)>, Error> {
    if !data.is_empty() && !data.ends_with(b"\n") {
        return Err(Error::Invalid);
    }
    let mut lines = BTreeMap::new();
    for name in names {
        lines.insert(*name, source(cwd, name)?.lines().count());
    }
    csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(data)
        .records()
        .map(|record| parse(record.map_err(|_| Error::Invalid)?, &lines))
        .collect()
}

#[derive(serde::Deserialize)]
struct CsvRow {
    nloc: u32,
    ccn: u32,
    _tokens: u32,
    parameters: u32,
    _length: u32,
    _location: String,
    file: String,
    symbol: String,
    signature: String,
    start_line: u32,
    end_line: u32,
}

fn parse(
    row: csv::StringRecord,
    lines: &BTreeMap<&str, usize>,
) -> Result<(Function, String), Error> {
    if row.len() != 11 {
        return Err(Error::Invalid);
    }
    let CsvRow {
        nloc,
        ccn,
        parameters,
        file,
        symbol,
        signature,
        start_line,
        end_line,
        ..
    } = row.deserialize(None).map_err(|_| Error::Invalid)?;
    let max = lines.get(file.as_str()).ok_or(Error::Invalid)?;
    if start_line == 0 || end_line < start_line || end_line as usize > *max {
        return Err(Error::Invalid);
    }
    if symbol.is_empty() || ccn == 0 || nloc == 0 {
        return Err(Error::Invalid);
    }
    Ok((
        Function {
            file,
            symbol,
            range: Range {
                start_line,
                end_line,
                start_column: None,
                end_column: None,
            },
            nloc,
            ccn,
            parameters,
        },
        signature,
    ))
}

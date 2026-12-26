use super::{AnalysisError as Error, Runner, Tools, checked, source};
use crate::domain::{Cognitive, Range};
use std::path::Path;

const BRIDGE: &str = include_str!("complexipy.py");

pub(crate) fn analyze(
    runner: &dyn Runner,
    tools: &Tools,
    cwd: &Path,
    names: &[&str],
) -> Result<Vec<Cognitive>, Error> {
    let mut args = vec!["-I", "-B", "-c", BRIDGE];
    let mut inputs = Vec::new();
    for &name in names.iter().filter(|name| name.ends_with(".py")) {
        inputs.push((name, source(cwd, name)?.lines().count()));
        args.push(name);
    }
    if inputs.is_empty() {
        return Ok(vec![]);
    }
    let bytes = checked(runner.run(&tools.python, &args, cwd)?)?;
    decode(&bytes, &inputs)
}

#[derive(serde::Deserialize)]
struct FileScores(String, Vec<(String, u32, u32, u32)>);

fn decode(bytes: &[u8], inputs: &[(&str, usize)]) -> Result<Vec<Cognitive>, Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| Error::Invalid)?;
    if !text.ends_with('\n') || text.lines().count() != inputs.len() {
        return Err(Error::Invalid);
    }
    let mut scores = vec![];
    for (row, &(name, lines)) in text.lines().zip(inputs) {
        let FileScores(file, functions) = serde_json::from_str(row).map_err(|_| Error::Invalid)?;
        if file != name {
            return Err(Error::Invalid);
        }
        for (symbol, start_line, end_line, score) in functions {
            let range = location(start_line, end_line, lines)?;
            if symbol.is_empty() {
                return Err(Error::Invalid);
            }
            scores.push(Cognitive {
                file: file.clone(),
                symbol,
                range,
                score,
            });
        }
    }
    Ok(scores)
}
fn location(start_line: u32, end_line: u32, lines: usize) -> Result<Range, Error> {
    if start_line == 0 || end_line < start_line || end_line as usize > lines {
        return Err(Error::Invalid);
    }
    Ok(Range {
        start_line,
        end_line,
        start_column: None,
        end_column: None,
    })
}

#[test]
fn rejects_incomplete_unmapped_or_malformed_results() {
    for bad in [
        "",
        "[]\n",
        "[\"a.py\",[]]",
        "[\"a.py\",[]]\n[\"a.py\",[]]\n",
        "[\"b.py\",[]]\n",
        "[\"a.py\",[[\"f\",0,2,1]]]\n",
        "[\"a.py\",[[\"f\",1,4,1]]]\n",
        "[\"a.py\",[[\"f\",1,1,-1]]]\n",
    ] {
        assert!(decode(bad.as_bytes(), &[("a.py", 2)]).is_err());
    }
}

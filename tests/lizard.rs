use sourceguard::analyzers::{Tools, lizard, process::Process};
use std::path::Path;

#[test]
fn real_metrics_and_locations() {
    let runner = Process::default();
    let tools = Tools::discover(&runner).unwrap();
    let cwd = Path::new("tests/fixtures/metrics");
    let names = ["sample.py", "sample.rs", "sample.ts"];
    let metrics = lizard::analyze(&runner, &tools, cwd, &names).unwrap();
    assert_eq!(
        metrics,
        lizard::decode(include_bytes!("golden/metrics.csv"), cwd, &names).unwrap()
    );
    assert_eq!(metrics.len(), 3);
    for (row, (file, n)) in metrics.iter().zip(names.into_iter().zip([4, 6, 6])) {
        assert_eq!(row.file, file);
        assert_eq!(row.symbol, "choose");
        assert_eq!((row.ccn, row.nloc, row.parameters), (2, n, 2));
        assert_eq!((row.range.start_line, row.range.end_line), (1, n));
    }
    assert!(lizard::analyze(&runner, &tools, cwd, &["missing.rs"]).is_err());
}

#[test]
fn malformed_or_unmapped_csv_fails_closed() {
    let cwd = Path::new("tests/fixtures/metrics");
    for bytes in [
        "oops\n",
        "1,1,1,0,1,x,sample.rs,x,x,0,1\n",
        "1,1,1,0,1,x,../sample.rs,x,x,1,1\n",
        "1,1,1,0,1,x,sample.rs,x,x,1,7\n",
        "1,1,1,0,1,x,sample.rs,x,x,1,1",
    ] {
        assert!(lizard::decode(bytes.as_bytes(), cwd, &["sample.rs"]).is_err());
    }
}
#[test]
fn csv_escaping() {
    let dir = tempfile::tempdir().unwrap();
    let name = "a, \"b.rs";
    std::fs::write(dir.path().join(name), "fn f() {}").unwrap();
    let data = b"1,1,1,0,1,x,\"a, \"\"b.rs\",\"f, \"\"b\",x,1,1\n";
    assert_eq!(
        lizard::decode(data, dir.path(), &[name]).unwrap()[0].symbol,
        "f, \"b"
    );
}
#[test]
fn rejects_in_source_metric_suppression() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.rs"),
        concat!("// #lizard", " forgive\nfn sample() {}"),
    )
    .unwrap();
    let runner = Process::default();
    let tools = Tools::discover(&runner).unwrap();
    assert!(lizard::analyze(&runner, &tools, dir.path(), &["a.rs"]).is_err());
}

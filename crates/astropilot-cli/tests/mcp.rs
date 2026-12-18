//! The MCP server over stdio, end to end, on the simulated desktop.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

#[test]
fn mcp_round_trip() {
    let dir = std::env::temp_dir().join(format!("ap-mcp-{}", std::process::id()));
    let mut child = Command::new(env!("CARGO_BIN_EXE_astropilot"))
        .arg("mcp")
        .env("ASTROPILOT_MCP_FAKE", "1")
        .env("ASTROPILOT_DATA_DIR", &dir)
        .env("ASTROPILOT_CONFIG", dir.join("config.toml"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut call = |msg: &str| -> serde_json::Value {
        writeln!(stdin, "{msg}").unwrap();
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };
    let init = call(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#);
    assert_eq!(init["result"]["serverInfo"]["name"], "astropilot");
    let tools = call(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    assert!(tools["result"]["tools"].as_array().unwrap().len() >= 7);
    let act = call(
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"astropilot_act","arguments":{"lines":"scroll 10 10 0 240\npress ctrl+w"}}}"#,
    );
    let text = act["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("dry-run: scroll 10 10 0 240"), "{text}");
    let mode =
        call(r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"astropilot_set_mode","arguments":{"mode":"drive"}}}"#);
    assert_eq!(mode["result"]["isError"], true);
    let obs = call(r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"astropilot_observe","arguments":{}}}"#);
    assert_eq!(obs["result"]["content"][0]["type"], "image");
    drop(stdin);
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(dir);
}

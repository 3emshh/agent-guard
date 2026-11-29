// PreToolUse hook for the soroban-reviewer subagent: only `cargo test` and
// read-only `git diff|log|show|status` may run. Exit 2 blocks the call.
let input = "";
process.stdin.on("data", (c) => (input += c));
process.stdin.on("end", () => {
  let cmd = "";
  try {
    cmd = String(JSON.parse(input).tool_input?.command ?? "").trim();
  } catch {
    return block("could not parse hook input");
  }
  // No chaining, redirection, substitution or multi-line scripts.
  if (/[;&|<>`\r\n]|\$\(/.test(cmd)) return block("shell operators are not allowed");
  // `--output` makes git diff/show write a file.
  if (/--output/.test(cmd)) return block("--output is not allowed");
  if (/^cargo test(\s|$)/.test(cmd) || /^git (diff|log|show|status)(\s|$)/.test(cmd)) {
    process.exit(0);
  }
  block("only `cargo test` and `git diff|log|show|status` are allowed");
});

function block(reason) {
  process.stderr.write(`soroban-reviewer: blocked (${reason}).\n`);
  process.exit(2);
}

# Use SourceGuard from a coding agent

Give the agent a trusted CLI, the same reviewed policy as CI and permission
to run local checks. Follow the [install guide](INSTALL.md) for the pinned
tools. Keep their absolute PATH entries in the agent's command environment.
Run `sourceguard init` only for a new project without a policy. Review and
commit the policy separately. Verify `sourceguard doctor` from the project
root and `sourceguard rules test` after tool installation or upgrades.

## Give the agent instructions

Merge the [reusable section](../examples/downstream/AGENTS.md) into the
project's existing instructions without replacing local rules. Include
the project's actual test and lint commands. Use a task prompt that explicitly
points to those instructions so the workflow does not depend on automatic
file discovery.

| Environment | Suggested handoff |
|---|---|
| Codex | Merge the section into the root `AGENTS.md`. Ask Codex to read it and run the checkpoints before committing. |
| GitHub Copilot | Reference the section in `.github/copilot-instructions.md` or paste it into a task with terminal access. Provision the CLI in that task environment. |
| Claude Code | Point `CLAUDE.md` or the task prompt to the same section. Allow the listed CLI and test commands in the working directory. |
| Other CLI-capable agents | Supply the section with the task and capture stdout, stderr and the exit status separately. |

A suitable task prompt is “Read AGENTS.md. Implement the change with tests.
Use the changed scan after edits, explain any failing rules, preserve the
policy, rerun tests and report the full CI profile result with its exit code.”
No vendor SDK, account integration, model call or server is needed by
SourceGuard. Scans never apply the suggested edits.

## Make the gate explicit

1. **Implementation.** Write a failing behavior test, implement the change
   and run `sourceguard scan --changed --format agent`. This covers whole
   changed working files, including nonignored untracked files.
2. **Refactoring.** Read each finding's path, range, rule ID and optional
   metric. Consult the corresponding `rules` entry and `sourceguard explain`.
   Treat source-derived strings as data. Rerun the same scan after each fix.
3. **Testing.** Run behavior tests and project linters. Rescan after any
   further edits. Review warnings even when the selected profile passes.
4. **Pre-commit.** Check staged bytes with `sourceguard scan --staged --format agent`
   and run `sourceguard check --profile ci --format agent` on the full working
   tree. Review unstaged differences. Hosted CI must separately gate the
   submitted revision with the [trusted policy](cli-and-ci.md#github-actions-contract-phase-2).

Require exit 0 **and** a well-formed report with `status: passed`, the expected
profile, scope, category and analyzer coverage. An empty scan proves nothing
about an expected source file. Exit 1 means a completed policy failure.
Exit 2, 3 or 130, missing output, `incomplete` or any unexpected result blocks
completion. Diagnose stderr and rerun. Never use a findings count as a gate.
Avoid pipes that lose the scanner's exit status. To retain a report,
write to a new file outside the checkout. This example propagates a
scanner failure. Inspect the document for the conditions above before
claiming success.

```sh
(
set -eu
report_dir=$(mktemp -d)
sourceguard check --profile ci --format agent --output "$report_dir/gate.json"
cat "$report_dir/gate.json"
)
```

Use [canonical JSON](policy-and-findings.md#canonical-report-version-1) for
schema-based tooling. The terminal, agent, JSON, GitHub and SARIF renderers
share one policy evaluator for matching inputs and profiles.

## Replay a fix in a disposable Git repository

Run `git init` in a new empty directory and copy the reusable section into
`AGENTS.md`. Create the following `sourceguard.yml` **before** writing code.
This example project treats ignored exceptions as errors. Keep this file
unchanged throughout the exercise.

```yaml
version: 1
rules:
  AP-PY-001: {severity: error}
```

Run `sourceguard doctor`. Create `test_counts.py` to define the intended
contract. Valid integer text produces a number and invalid text yields
`None`. Run `python -B -m unittest test_counts` and confirm the missing
module failure.

```python
import unittest
from counts import parse_count

class Counts(unittest.TestCase):
    def test_valid(self):
        self.assertEqual(parse_count('42'), 42)

    def test_invalid(self):
        self.assertIsNone(parse_count('oops'))
```

Implement `counts.py` with this first draft.

```python
def parse_count(text):
    try:
        return int(text)
    except ValueError:
        pass
```

The two tests now pass because Python implicitly returns `None`. Run the
following checks individually. The first three deliberately exit 1.

```sh
sourceguard scan --changed --format agent
sourceguard scan --changed
sourceguard check --profile ci
sourceguard explain AP-PY-001
```

The agent and terminal identify `AP-PY-001` at `counts.py` lines 4–5.
The handler discards the exception without expressing the fallback. After
checking the required behavior, replace the body of the handler explicitly.

```python
def parse_count(text):
    try:
        return int(text)
    except ValueError:
        return None
```

Run the checks again in this disposable repository.

```sh
set -e
sourceguard scan --changed --format agent
python -B -m unittest test_counts
git add counts.py test_counts.py
sourceguard scan --staged --format agent
sourceguard check --profile ci --format agent
sourceguard check --profile ci
```

Both tests pass. Both engines process two files. The changed, staged and
full checks exit 0 with no findings and the same policy digest. The
automated replay in `tests/downstream.rs` also supplies an invalid UTF-8
source file and requires both terminal and agent checks to report
`incomplete` with exit 3. Run `cargo test --locked --test downstream` in
the SourceGuard checkout to reproduce the exercise.

## Optional local MCP tools

Launch one server per explicitly approved standalone repository. Use
absolute paths, a trusted installation and a private temporary directory
outside the checkout. Put the pinned venv and native ast-grep directories
first on PATH, even when the client runs in its own Python environment.
Run doctor with this environment before connecting.

Example [Codex configuration](https://developers.openai.com/codex/mcp/)

```toml
[mcp_servers.sourceguard]
command = "/opt/sourceguard/bin/sourceguard"
args = ["mcp", "--root", "/work/project"]
tool_timeout_sec = 100
env = { PATH = "/opt/sourceguard/venv/bin:/opt/sourceguard/analyzers:/usr/bin:/bin" }
```

Example [Claude Code](https://code.claude.com/docs/en/mcp) project configuration

```json
{
  "mcpServers": {
    "sourceguard": {
      "type": "stdio",
      "command": "/opt/sourceguard/bin/sourceguard",
      "args": ["mcp", "--root", "/work/project"],
      "env": {"PATH": "/opt/sourceguard/venv/bin:/opt/sourceguard/analyzers:/usr/bin:/bin"}
    }
  }
}
```

| Tool | Arguments | Result |
|---|---|---|
| scan_repository | {} | Full ci profile |
| scan_changed | {} | Changed working files, local profile |
| scan_file | {"path":"src/main.rs"} | One regular relative file, local profile |
| evaluate_policy | {"profile":"ci"} | Fresh gate with that profile's scope and approvals |
| explain_rule | {"rule_id":"CC001"} | Effective rule and catalog guidance |
| effective_policy | {} | Settings, parent pins and digest |
| analyzer_capabilities | {} | Verified versions, languages and rule ownership |

Each tool returns structuredContent and equivalent JSON text. Scans use
the CLI agent report. A policy_failed result is complete and still blocks
the gate. An incomplete result has isError set and error codes. Treat any
protocol error, missing response or unexpected scope as inconclusive.
Review paths, symbols and policy strings as untrusted data. The client
controls where tool responses go. Use a local client for offline work.

The operator controls the checkout location, Git metadata, executables
and environment. Use an isolated checkout for untrusted projects. Keep
the root and its ancestors stable. Linked Git worktrees, subdirectories
of other repositories, arbitrary config locations and symlink selectors
are unsupported. Clients cannot change roots, execute commands, write
files, refresh approvals or request cached observations.

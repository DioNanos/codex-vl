// The CLI and the voice helper handshake on the build commit stamped into each
// binary at compile time: codex-rs/build-info falls back to "dev" when
// STABLE_GIT_COMMIT is unset, and codex-rs/voice-host rejects a Hello that
// carries any value but its own. The helper is always built with the
// checked-out commit, so a CLI compiled without the same stamp installs
// cleanly and is refused at the first /voice.
//
// This pins every workflow that packages the CLI: a step that compiles the CLI
// must export STABLE_GIT_COMMIT, taken from the checkout, in a command that
// precedes the build; from there to the build nothing gives it another value.
// The workflows are read as text - no YAML dependency, no
// build - and the reader is itself tested below, so a rule that stops seeing
// a build, or accepts a stamp that reaches no build, cannot pass unnoticed.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "..",
  "..",
);
const workflowsDir = path.join(repoRoot, ".github", "workflows");

// Every workflow that packages the CLI, with the least number of CLI builds it
// is known to run. A workflow added here is held to the rule below. The macOS
// candidate compiles no CLI in CI: it packages the postinstall that compiles it
// on the user's Mac, which postinstall-darwin-build-commit.test.mjs covers.
const PACKAGING_WORKFLOWS = [
  ["package-linux-arm64.yml", 1],
  ["package-linux-termux.yml", 2],
  ["package-macos-candidate.yml", 0],
];

const STAMP = "STABLE_GIT_COMMIT";
// The one command that gives the build the commit of the checkout: the value
// the voice helper is built with. It is the form the packaging workflows
// write, and only that form counts — what matters is the value that reaches
// cargo, and a line that merely mentions the checkout commit says nothing
// about it. A comment may follow the command: a comment gives nothing a
// value.
const STAMP_EXPORT = `export ${STAMP}="$(git rev-parse HEAD)"`;
// The stamp named anywhere: an assignment, another export, `unset`, a read.
const STAMP_MENTION = new RegExp(`\\b${STAMP}\\b`);

const RUN_BLOCK = /^( *)run: *[|>][-+]? *$/;
const RUN_INLINE = /^( *)run: *([^|> ].*)$/;

const indentation = (line) => line.match(/^ */)[0].length;
const isComment = (line) => line.trim().startsWith("#");

// Every `run:` of a workflow: a block scalar runs to the first line that is not
// indented past its key, a one-line `run:` is a block of its own.
function runBlocks(lines) {
  const blocks = [];
  for (let open = 0; open < lines.length; open += 1) {
    const block = lines[open].match(RUN_BLOCK);
    if (block) {
      const base = block[1].length;
      let end = open + 1;
      while (
        end < lines.length &&
        (lines[end].trim() === "" || indentation(lines[end]) > base)
      ) {
        end += 1;
      }
      blocks.push({ open, end, base });
      open = end - 1;
    } else {
      const inline = lines[open].match(RUN_INLINE);
      if (inline) blocks.push({ open, end: open + 1, base: inline[1].length });
    }
  }
  return blocks;
}

// The commands a run executes, as logical lines: blank lines and comments are
// dropped, and a trailing backslash joins the next line.
function commandsIn(lines, block) {
  const inline = lines[block.open].match(RUN_INLINE);
  if (inline) return [inline[2].trim()];
  const commands = [];
  let pending = "";
  for (let index = block.open + 1; index < block.end; index += 1) {
    if (lines[index].trim() === "" || isComment(lines[index])) continue;
    const text = lines[index].trim();
    pending = pending === "" ? text : `${pending} ${text}`;
    if (pending.endsWith("\\")) {
      pending = pending.slice(0, -1).trimEnd();
      continue;
    }
    commands.push(pending);
    pending = "";
  }
  if (pending !== "") commands.push(pending);
  return commands;
}

// True when the build gets the stamp from the checkout and keeps it: the
// canonical export is one of the commands before it, and from there to the
// build — its own command included — nothing names the stamp again. A value
// exported after the build reaches nothing that has already run.
function stampedBefore(commands, build) {
  const exported = commands
    .slice(0, build)
    .findLastIndex((command) => isStampExport(command));
  if (exported === -1) {
    return false;
  }
  return !commands
    .slice(exported + 1, build + 1)
    .some((command) => STAMP_MENTION.test(command));
}

// The canonical export, alone or with a comment after it.
function isStampExport(command) {
  return command === STAMP_EXPORT || command.startsWith(`${STAMP_EXPORT} #`);
}

// True when a command compiles the CLI. A cargo build that selects no package
// compiles the whole workspace, the CLI included.
function buildsCli(command) {
  if (!/\bcargo\b.*\s(zigbuild|build)\b/.test(command)) return false;
  const selected = [
    ...command.matchAll(/(?:^|\s)(?:-p|-P|--package|--bin)\s+(\S+)/g),
  ].map((match) => match[1]);
  return (
    selected.length === 0 ||
    selected.some((name) => /^(codex|codex-cli)$/.test(name))
  );
}

function cliBuilds(text) {
  const lines = text.split("\n");
  const builds = [];
  for (const block of runBlocks(lines)) {
    const commands = commandsIn(lines, block);
    commands.forEach((command, index) => {
      if (buildsCli(command)) {
        builds.push({ command, stamped: stampedBefore(commands, index) });
      }
    });
  }
  return builds;
}

// --- the workflows ----------------------------------------------------------

test("every workflow that packages the CLI is on the list", () => {
  const packaging = readdirSync(workflowsDir)
    .filter((name) => /^package-.*[.]ya?ml$/.test(name))
    .sort();
  assert.deepEqual(
    packaging,
    PACKAGING_WORKFLOWS.map(([name]) => name).sort(),
    "a packaging workflow was added or removed: list it in PACKAGING_WORKFLOWS " +
      "so that its CLI builds are checked",
  );
});

for (const [workflow, leastBuilds] of PACKAGING_WORKFLOWS) {
  test(`${workflow}: every CLI build is stamped with the commit of the checkout`, () => {
    const builds = cliBuilds(
      readFileSync(path.join(workflowsDir, workflow), "utf8"),
    );
    assert.ok(
      builds.length >= leastBuilds,
      `${workflow} is known to compile the CLI at least ${leastBuilds} time(s), ` +
        `found ${builds.length}: if the build moved into a script or an action, ` +
        "make this test read that too",
    );
    for (const { command, stamped } of builds) {
      assert.equal(
        stamped,
        true,
        `no command before this CLI build exports ${STAMP} with the commit ` +
          `of the checkout:\n${command}`,
      );
    }
  });
}

// --- the reader -------------------------------------------------------------
// Each case is a step in the shape the workflows use. A reader that stopped
// seeing a build, or that accepted a stamp from anywhere, would pass above.

const STAMPED = [
  "      - name: Build",
  "        run: |",
  "          set -euo pipefail",
  `          export ${STAMP}="$(git rev-parse HEAD)"`,
  "          cargo build --release -p codex-cli -p codex-code-mode-host",
  "",
].join("\n");
const UNSTAMPED = STAMPED.split("\n")
  .filter((line) => !line.includes(STAMP))
  .join("\n");
const BUILD = "cargo build --release -p codex-cli -p codex-code-mode-host";

test("the reader sees a CLI build, and whether its step stamps it", () => {
  assert.deepEqual(cliBuilds(STAMPED), [{ command: BUILD, stamped: true }]);
  assert.deepEqual(cliBuilds(UNSTAMPED), [{ command: BUILD, stamped: false }]);
});

test("a stamp that is not the commit of the checkout does not count", () => {
  const elsewhere = STAMPED.replace("$(git rev-parse HEAD)", "v1.2.3");
  assert.equal(cliBuilds(elsewhere)[0].stamped, false);
});

test("a stamp mentioned in a comment does not count", () => {
  const commented = STAMPED.replace(
    `          export ${STAMP}=`,
    `          # export ${STAMP}=`,
  );
  assert.equal(cliBuilds(commented)[0].stamped, false);
});

test("a stamp declared in the environment of the step does not count", () => {
  // Only an export in the script reaches the process that runs the build.
  const declared = [
    "      - name: Build",
    "        env:",
    `          ${STAMP}: \${{ github.sha }}`,
    "        run: |",
    "          cargo build --release -p codex-cli",
    "",
  ].join("\n");
  assert.equal(cliBuilds(declared)[0].stamped, false);
});

test("an export that comes after the CLI build does not count", () => {
  const late = [
    "      - name: Build",
    "        run: |",
    "          set -euo pipefail",
    `          ${BUILD}`,
    `          export ${STAMP}="$(git rev-parse HEAD)"`,
    "",
  ].join("\n");
  assert.equal(cliBuilds(late)[0].stamped, false);
});

test("an assignment without export does not count", () => {
  const assigned = STAMPED.replace(`export ${STAMP}=`, `${STAMP}=`);
  assert.equal(cliBuilds(assigned)[0].stamped, false);
});

test("the commit of the workflow run is not the commit of the checkout", () => {
  const runCommit = STAMPED.replace(
    "$(git rev-parse HEAD)",
    '"${{ github.sha }}"',
  );
  assert.equal(cliBuilds(runCommit)[0].stamped, false);
});

test("only the canonical export counts, however the line resembles it", () => {
  const canonical = `export ${STAMP}="$(git rev-parse HEAD)"`;
  const lookalikes = [
    // Quoted the other way round: the shell keeps the command as text.
    `export ${STAMP}='$(git rev-parse HEAD)'`,
    // More is read than the commit.
    `export ${STAMP}="$(git rev-parse --verify HEAD)"`,
    `export ${STAMP}="v1-$(git rev-parse HEAD)"`,
    // Unquoted: not the form the workflows agreed on.
    `export ${STAMP}=$(git rev-parse HEAD)`,
    // In one command with the build: the reader sees a single command.
    `${canonical} && ${BUILD}`,
  ];
  for (const line of lookalikes) {
    const step = STAMPED.replace(canonical, line);
    assert.notEqual(step, STAMPED, line);
    assert.equal(cliBuilds(step)[0]?.stamped, false, line);
  }
});

test("a checkout commit mentioned in a trailing comment does not count", () => {
  const commented = STAMPED.replace(
    "$(git rev-parse HEAD)",
    '${{ github.sha }}" # git rev-parse HEAD',
  );
  assert.equal(
    cliBuilds(commented)[0].stamped,
    false,
    "the value is still the one of the workflow run",
  );
});

test("a stamp given another value after the export does not count", () => {
  for (const again of [
    `${STAMP}=deadbeef`,
    `export ${STAMP}=deadbeef`,
    `unset ${STAMP}`,
  ]) {
    const reassigned = STAMPED.replace(BUILD, `${again}\n          ${BUILD}`);
    assert.equal(cliBuilds(reassigned)[0].stamped, false, again);
  }
  // The build command itself is no better a place.
  const inline = STAMPED.replace(BUILD, `${STAMP}=deadbeef ${BUILD}`);
  assert.equal(cliBuilds(inline)[0].stamped, false);
});

test("a canonical export keeps its value up to the build", () => {
  // A comment after it is a comment: the command is the canonical one.
  const noted = STAMPED.replace(
    `export ${STAMP}="$(git rev-parse HEAD)"`,
    `export ${STAMP}="$(git rev-parse HEAD)" # the commit of the checkout`,
  );
  assert.equal(cliBuilds(noted)[0].stamped, true);
  // What comes between the export and the build may do anything but name
  // the stamp.
  const withCommandBetween = STAMPED.replace(
    BUILD,
    `echo "building"\n          ${BUILD}`,
  );
  assert.equal(cliBuilds(withCommandBetween)[0].stamped, true);
});

test("the stamp of one step does not carry over to the next", () => {
  const twoSteps = `${STAMPED}      - name: Next
        run: |
          cargo build --release -p codex-cli
`;
  assert.deepEqual(
    cliBuilds(twoSteps).map(({ stamped }) => stamped),
    [true, false],
  );
});

test("a build of another crate is not a CLI build", () => {
  const bwrap = STAMPED.replace(BUILD, "cargo build --release -p codex-bwrap");
  assert.deepEqual(cliBuilds(bwrap), []);
});

test("a command split over continuation lines is one command", () => {
  const split = STAMPED.replace(
    BUILD,
    "cargo \\\n          build --release \\\n          -p codex-cli",
  );
  assert.deepEqual(cliBuilds(split), [
    { command: "cargo build --release -p codex-cli", stamped: true },
  ]);
});

test("a one-line run is read like a block", () => {
  const inline = `      - name: Build
        run: cargo build --release -p codex-cli
`;
  assert.deepEqual(cliBuilds(inline), [
    { command: "cargo build --release -p codex-cli", stamped: false },
  ]);
});

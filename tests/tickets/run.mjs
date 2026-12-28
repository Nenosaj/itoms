import { spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../..", import.meta.url));
const args = process.argv.slice(2);
const suite = args.find((arg) => !arg.startsWith("--")) ?? "all";
const coverage = args.includes("--coverage");
if (
  !["all", "rust", "browser", "ui", "opt-in"].includes(suite) ||
  args.some((arg) => arg !== suite && arg !== "--coverage")
) {
  throw new Error(
    "Usage: node tests/tickets/run.mjs [all|rust|browser|ui|opt-in] [--coverage]",
  );
}
const compose = [
  "compose",
  "-p",
  "itoms-ticket-test-" + randomBytes(12).toString("hex"),
  "-f",
  "tests/tickets/compose.yaml",
];
const env = { ...process.env };
const failures = [];

function command(name, parameters, { capture = false, overrides = {} } = {}) {
  // npm.cmd requires a command interpreter on Windows. All arguments passed
  // to it below are fixed strings defined by this test runner.
  const windowsNpm = name === "npm" && process.platform === "win32";
  const executable = windowsNpm ? (process.env.ComSpec ?? "cmd.exe") : name;
  const argv = windowsNpm ? ["/d", "/c", "npm.cmd", ...parameters] : parameters;
  const result = spawnSync(executable, argv, {
    cwd: root,
    env: { ...env, ...overrides },
    encoding: "utf8",
    stdio: capture ? ["ignore", "pipe", "inherit"] : "inherit",
  });
  if (result.error) throw result.error;
  if (result.status !== 0)
    throw new Error(
      `${name} ${parameters.join(" ")} exited ${result.status ?? result.signal}`,
    );
  return result.stdout?.trim();
}

function check(name, parameters, options) {
  try {
    command(name, parameters, options);
  } catch (error) {
    failures.push(error.message);
  }
}

let ownsProject = false;
try {
  if (
    suite !== "rust" &&
    !existsSync(
      new URL(
        "../../web/tests/browser-tools/node_modules/playwright-core/package.json",
        import.meta.url,
      ),
    )
  ) {
    throw new Error(
      "Install browser tools using npm --prefix web/tests/browser-tools ci --ignore-scripts",
    );
  }
  if (suite !== "ui") {
    const host = command(
      "docker",
      ["context", "inspect", "--format", "{{.Endpoints.docker.Host}}"],
      { capture: true },
    );
    if (
      !/^(npipe:|unix:)/.test(host) ||
      (env.DOCKER_HOST && !/^(npipe:|unix:)/.test(env.DOCKER_HOST))
    ) {
      throw new Error("Use a local Docker socket for the disposable database");
    }
    env.ITOMS_TEST_PG_PASSWORD = randomBytes(32).toString("hex");
    ownsProject = true;
    command("docker", [...compose, "up", "-d", "--wait", "db"]);
    const binding = command("docker", [...compose, "port", "db", "5432"], {
      capture: true,
    });
    const match = /^127\.0\.0\.1:(\d+)$/.exec(binding);
    if (!match || match[1] === "55432")
      throw new Error(
        "Test PostgreSQL did not bind to a separate loopback port",
      );
    env.ITOMS_TEST_PG_PORT = match[1];
  }

  if (suite === "all") {
    check("cargo", ["fmt", "--check"]);
    check("cargo", [
      "clippy",
      "--locked",
      "--all-targets",
      "--",
      "-D",
      "warnings",
    ]);
    check("cargo", ["build", "--locked"]);
    for (const script of ["format", "lint", "typecheck", "build"])
      check("npm", ["--prefix", "web", "run", script]);
    if (coverage) {
      check("node", [
        "--test",
        "--experimental-test-coverage",
        "--test-coverage-include=web/src/probes.ts",
        "--test-coverage-include=web/src/calendar/dates.ts",
        "web/tests/probes.test.mjs",
        "web/tests/calendar.test.mjs",
      ]);
    } else {
      check("npm", ["--prefix", "web", "test"]);
    }
  }
  if (suite === "all" || suite === "rust" || suite === "opt-in") {
    check("cargo", [
      "test",
      "--locked",
      "--",
      suite === "opt-in" ? "--ignored" : "--include-ignored",
      "--skip",
      "ticket_browser_live",
      "--test-threads=1",
    ]);
  }
  if (suite === "all" || suite === "ui") {
    check(
      "node",
      [
        "--test",
        "--test-concurrency=1",
        "web/tests/tickets.ui.test.mjs",
        "web/tests/calendar.ui.test.mjs",
        "web/tests/operations.ui.test.mjs",
        "web/tests/service.ui.test.mjs",
      ],
      {
        overrides: { ITOMS_TEST_UI_COVERAGE: coverage ? "1" : "0" },
      },
    );
  }
  if (suite === "all" || suite === "browser" || suite === "opt-in") {
    check(
      "cargo",
      [
        "test",
        "--locked",
        "ticket_browser_live",
        "--",
        "--ignored",
        "--nocapture",
      ],
      { overrides: { ITOMS_TEST_BROWSER: "1" } },
    );
  }
} finally {
  if (ownsProject) check("docker", [...compose, "down", "--volumes"]);
}
if (failures.length) {
  for (const failure of failures) console.error(failure);
  process.exitCode = 1;
}

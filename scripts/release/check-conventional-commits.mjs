// Validate that every non-merge commit subject in a pull request follows the
// Conventional Commits format expected by Release Please.
//
// Usage in GitHub Actions:
//   GITHUB_REPOSITORY=owner/repo PR_NUMBER=123 GH_TOKEN=... \
//     node scripts/release/check-conventional-commits.mjs

import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

export const ALLOWED_TYPES = Object.freeze([
  "feat",
  "fix",
  "docs",
  "style",
  "refactor",
  "perf",
  "test",
  "build",
  "ci",
  "chore",
  "revert",
]);

const CONVENTIONAL_SUBJECT_RE = new RegExp(
  `^(?:${ALLOWED_TYPES.join("|")})(?:\\((?!\\s)[^()\\r\\n]+(?<!\\s)\\))?!?: \\S.*$`,
);

export function commitSubject(message) {
  if (typeof message !== "string") return "";
  return message.split(/\r?\n/, 1)[0].trimEnd();
}

export function isValidConventionalSubject(subject) {
  if (typeof subject !== "string") return false;
  const firstLine = commitSubject(subject);
  return CONVENTIONAL_SUBJECT_RE.test(firstLine);
}

export function validatePullRequestCommits(commits) {
  const checked = [];
  const invalid = [];

  for (const commit of commits) {
    const parents = Array.isArray(commit.parents) ? commit.parents : [];
    if (parents.length >= 2) {
      continue;
    }
    const sha = typeof commit.sha === "string" ? commit.sha : "";
    const subject = commitSubject(commit.subject ?? commit.commit?.message ?? "");
    checked.push({ sha, subject });
    if (!isValidConventionalSubject(subject)) {
      invalid.push({ sha, subject });
    }
  }

  return {
    ok: invalid.length === 0,
    checkedCount: checked.length,
    invalid,
  };
}

function fetchPullRequestCommits(repo, prNumber) {
  const raw = execFileSync(
    "gh",
    [
      "api",
      "--paginate",
      `repos/${repo}/pulls/${prNumber}/commits?per_page=100`,
      "--jq",
      ".[] | {sha, parents: (.parents // []), subject: ((.commit.message // \"\") | split(\"\\n\")[0])}",
    ],
    { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 },
  ).trim();
  if (!raw) return [];
  return raw
    .split(/\r?\n/)
    .filter(Boolean)
    .map((line) => JSON.parse(line));
}

function main() {
  const repo = process.env.GITHUB_REPOSITORY;
  const prNumber = process.env.PR_NUMBER;
  if (!repo || !prNumber) {
    console.error("missing required GITHUB_REPOSITORY or PR_NUMBER environment variable");
    process.exit(2);
  }
  if (!/^\d+$/.test(prNumber)) {
    console.error(`invalid PR_NUMBER: ${prNumber}`);
    process.exit(2);
  }

  const commits = fetchPullRequestCommits(repo, prNumber);
  const result = validatePullRequestCommits(commits);

  if (!result.ok) {
    console.error(
      `Found ${result.invalid.length} non-conventional commit subject(s) in PR #${prNumber}:`,
    );
    for (const entry of result.invalid) {
      console.error(`  - ${entry.sha.slice(0, 12)}: ${JSON.stringify(entry.subject)}`);
    }
    console.error(
      `Expected "<type>[optional (scope)][!]: <description>" with type in: ${ALLOWED_TYPES.join(", ")}`,
    );
    process.exit(1);
  }

  console.log(
    `Validated ${result.checkedCount} non-merge commit subject(s) in PR #${prNumber}.`,
  );
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  main();
}

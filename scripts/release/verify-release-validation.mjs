// Enforce the release validation rule (docs/publishing.md, docs/validation.md,
// ADR-0027): a release requires passing full Nightly (`nightly.yml`) and Deep
// (`deep.yml`) validation runs on the candidate commit.
//
// Modes:
//   --mode pr     Check an open `release-please--*` PR targeting `main`
//                 (requires `PR_BASE_SHA`, `PR_HEAD_SHA`, `GITHUB_REPOSITORY`).
//   --mode push   Guard `publish.yml` on `push` to `main` before Release Please
//                 tags a release (requires `PUSH_AFTER`, `GITHUB_REPOSITORY`;
//                 uses `PUSH_BEFORE` when available). Ordinary non-release
//                 pushes pass through so Release Please keeps updating the
//                 open release PR.
//   --mode commit Check a specific release commit SHA (used by `validate-release`
//                 before `publish-crates`, covering both automatic releases and
//                 `workflow_dispatch` retries; requires `RELEASE_SHA`,
//                 `GITHUB_REPOSITORY`).

import { execFileSync } from "node:child_process";
import { appendFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { SECONDARY_LOCKFILES } from "./verify-release-source.mjs";

const MAX_BUFFER = 32 * 1024 * 1024;

/**
 * Required validation workflows and the completed `success` jobs that prove a
 * run covered the full tier (rather than a single-component or wrong-tier
 * `workflow_dispatch`).
 */
export const REQUIRED_WORKFLOWS = [
  {
    id: "nightly",
    file: "nightly.yml",
    label: "Nightly validation",
    requiredSuccessJobs: [
      "families (jpeg) / gate",
      "families (webp) / gate",
      "families (jxl) / gate",
      "families (avif) / gate",
      "macos-workspace / workspace",
      "performance-smoke / smoke",
      "advisory-audit",
      "icc-exhaustive",
      "gate",
    ],
    requiredSuccessPrefixes: ["fuzz-smoke / "],
    forbiddenSkippedJobs: [
      "macos-workspace",
      "fuzz-smoke",
      "performance-smoke",
      "kernel-bench",
      "advisory-audit",
      "icc-exhaustive",
    ],
  },
  {
    id: "deep",
    file: "deep.yml",
    label: "Deep validation",
    requiredSuccessJobs: [
      "deep / families (jpeg) / gate",
      "deep / families (webp) / gate",
      "deep / families (jxl) / gate",
      "deep / families (avif) / gate",
      "deep / gate",
      "gate",
    ],
    requiredSuccessPrefixes: ["deep / fuzz-campaign / "],
    forbiddenSkippedJobs: ["deep / fuzz-campaign"],
  },
];

const PIN_RESTORE_SUBJECT = /^chore: preserve exact internal dependency pins$/;
const RELEASE_PLEASE_SUBJECT =
  /^chore\(main\): release ferrisma \d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\s+\(#\d+\))?$/;
const RELEASE_PLEASE_MERGE_SUBJECT =
  /^Merge pull request #\d+ from [^/\s]+\/release-please--/;

export function isPinRestoreSubject(subject) {
  return typeof subject === "string" && PIN_RESTORE_SUBJECT.test(subject.trim());
}

export function isReleasePleaseSubject(subject) {
  return typeof subject === "string" && RELEASE_PLEASE_SUBJECT.test(subject.trim());
}

export function isReleasePleaseMergeSubject(subject) {
  return typeof subject === "string" && RELEASE_PLEASE_MERGE_SUBJECT.test(subject.trim());
}

/**
 * Build the strict allowlist of files that a Release Please bump commit (or
 * exact-pin restore commit) may modify without invalidating validation of the
 * pre-release `main` commit.
 */
export function buildReleaseMetadataAllowlist(rootCargoToml) {
  const membersBlock = rootCargoToml.match(/^members = \[([\s\S]*?)^\]$/m)?.[1];
  if (!membersBlock) {
    throw new Error("could not find [workspace].members in Cargo.toml");
  }
  const memberPaths = [...membersBlock.matchAll(/"([^"]+)"/g)]
    .map((m) => m[1])
    .filter((m) => m !== ".");
  if (memberPaths.length === 0) {
    throw new Error("workspace members list in Cargo.toml is empty");
  }

  const allowlist = new Set([
    ".release-please-manifest.json",
    "CHANGELOG.md",
    "Cargo.toml",
    "Cargo.lock",
    ...SECONDARY_LOCKFILES,
  ]);
  for (const member of memberPaths) {
    allowlist.add(`${member}/Cargo.toml`);
  }
  return allowlist;
}

export function findUnexpectedReleaseFiles(changedFiles, allowlist) {
  return [...new Set(changedFiles.filter((file) => !allowlist.has(file)))].sort();
}

function isReleaseCommit(commit, allowlist) {
  if (!commit || !Array.isArray(commit.parents) || commit.parents.length === 0) {
    return { ok: false, reason: "commit has no parent" };
  }
  const subjectOk =
    isReleasePleaseSubject(commit.subject) ||
    (commit.parents.length >= 2 && isReleasePleaseMergeSubject(commit.subject));
  if (!subjectOk) {
    return { ok: false, reason: `commit subject "${commit.subject}" is not a Release Please commit` };
  }
  const changedFiles = commit.changedFiles ?? [];
  if (changedFiles.length === 0) {
    return { ok: false, reason: `release commit ${commit.sha} changed no files` };
  }
  if (!changedFiles.includes(".release-please-manifest.json")) {
    return {
      ok: false,
      reason: `release commit ${commit.sha} did not modify .release-please-manifest.json`,
    };
  }
  const unexpected = findUnexpectedReleaseFiles(changedFiles, allowlist);
  if (unexpected.length > 0) {
    return {
      ok: false,
      reason: `release commit ${commit.sha} modifies non-release files: ${unexpected.join(", ")}`,
    };
  }
  return { ok: true, reason: "release-metadata-only release commit" };
}

function isPinRestoreCommit(commit) {
  const changedFiles = commit?.changedFiles ?? [];
  return (
    Boolean(commit) &&
    Array.isArray(commit.parents) &&
    commit.parents.length === 1 &&
    isPinRestoreSubject(commit.subject) &&
    changedFiles.length === 1 &&
    changedFiles[0] === "Cargo.toml"
  );
}

/**
 * Resolve which commit SHA(s) may satisfy Nightly and Deep validation for a
 * release commit `sha`. Always checks `sha` itself; allows falling back to the
 * pre-release `main` parent commit ONLY when `sha` is a metadata-only Release
 * Please commit (or a `preserve-exact-pins` commit directly above one).
 */
export function resolveValidationCandidatesForCommit(sha, gitInspect, allowlist) {
  const top = gitInspect(sha);
  if (!top) {
    throw new Error(`could not inspect commit ${sha}`);
  }
  if (!Array.isArray(top.parents) || top.parents.length === 0) {
    return { commitSha: sha, fallbackSha: null, reason: `commit ${sha} has no parent` };
  }

  const directRelease = isReleaseCommit(top, allowlist);
  if (directRelease.ok) {
    return {
      commitSha: sha,
      fallbackSha: top.parents[0],
      reason: directRelease.reason,
    };
  }

  if (isPinRestoreCommit(top)) {
    const parentSha = top.parents[0];
    const parent = gitInspect(parentSha);
    if (!parent) {
      throw new Error(`could not inspect parent commit ${parentSha} of ${sha}`);
    }
    const parentRelease = isReleaseCommit(parent, allowlist);
    if (parentRelease.ok) {
      return {
        commitSha: sha,
        fallbackSha: parent.parents[0],
        reason: "release-metadata-only pin-restore + release commit",
      };
    }
    return {
      commitSha: sha,
      fallbackSha: null,
      reason: `pin-restore commit ${sha} is not directly above a valid release commit (${parentRelease.reason})`,
    };
  }

  return {
    commitSha: sha,
    fallbackSha: null,
    reason: directRelease.reason,
  };
}

/**
 * Resolve which commit SHA(s) may satisfy Nightly and Deep validation for an
 * open `release-please--*` pull request. Allows validating `baseSha` ONLY when
 * `baseSha` is an ancestor of `headSha`, every commit in `baseSha..headSha` is
 * a Release Please or exact-pin restore commit, `.release-please-manifest.json`
 * is updated, and every changed file is in the release-metadata allowlist.
 */
export function resolveValidationCandidatesForPr(baseSha, headSha, prInspect, allowlist) {
  if (!prInspect.isBaseAncestor) {
    return {
      commitSha: headSha,
      fallbackSha: null,
      reason: `release PR head ${headSha} is not based on current base ${baseSha}; wait for Release Please to rebase it`,
    };
  }

  const changedFiles = prInspect.changedFiles ?? [];
  if (changedFiles.length === 0) {
    return {
      commitSha: headSha,
      fallbackSha: null,
      reason: "release PR diff is empty",
    };
  }

  const unexpectedFiles = findUnexpectedReleaseFiles(changedFiles, allowlist);
  if (unexpectedFiles.length > 0) {
    return {
      commitSha: headSha,
      fallbackSha: null,
      reason: `release PR modifies non-release files: ${unexpectedFiles.join(", ")}`,
    };
  }

  if (!changedFiles.includes(".release-please-manifest.json")) {
    return {
      commitSha: headSha,
      fallbackSha: null,
      reason: "release PR does not modify .release-please-manifest.json",
    };
  }

  const commits = prInspect.commits ?? [];
  if (commits.length === 0) {
    return {
      commitSha: headSha,
      fallbackSha: null,
      reason: "release PR contains no commits",
    };
  }

  let sawReleaseCommit = false;
  for (const commit of commits) {
    if (isReleasePleaseSubject(commit.subject)) {
      sawReleaseCommit = true;
    } else if (!isPinRestoreSubject(commit.subject)) {
      return {
        commitSha: headSha,
        fallbackSha: null,
        reason: `release PR contains unexpected commit ${commit.sha} ("${commit.subject}")`,
      };
    }
  }
  if (!sawReleaseCommit) {
    return {
      commitSha: headSha,
      fallbackSha: null,
      reason: "release PR contains no Release Please commit",
    };
  }

  return {
    commitSha: headSha,
    fallbackSha: baseSha,
    reason: "release-metadata-only release PR",
  };
}

export function sortRunsNewestFirst(runs) {
  return [...runs].sort((a, b) => {
    const timeDiff = Date.parse(b.created_at ?? "") - Date.parse(a.created_at ?? "");
    if (!Number.isNaN(timeDiff) && timeDiff !== 0) return timeDiff;
    const numberDiff = (b.run_number ?? 0) - (a.run_number ?? 0);
    if (numberDiff !== 0) return numberDiff;
    return (b.id ?? 0) - (a.id ?? 0);
  });
}

export function isFullWorkflowRun(workflow, jobs) {
  const list = Array.isArray(jobs) ? jobs : [];
  const missing = [];

  for (const jobName of workflow.requiredSuccessJobs) {
    const match = list.find(
      (job) => job.name === jobName && job.status === "completed" && job.conclusion === "success",
    );
    if (!match) {
      missing.push(jobName);
    }
  }

  for (const prefix of workflow.requiredSuccessPrefixes ?? []) {
    const matches = list.filter((job) => typeof job.name === "string" && job.name.startsWith(prefix));
    const hasSuccess = matches.some(
      (job) => job.status === "completed" && job.conclusion === "success",
    );
    const hasFailure = matches.some(
      (job) =>
        job.status !== "completed" ||
        (job.conclusion !== "success" && job.conclusion !== "skipped"),
    );
    if (!hasSuccess) {
      missing.push(`${prefix}*`);
    } else if (hasFailure) {
      missing.push(`${prefix}* (failed or incomplete)`);
    }
  }

  for (const forbidden of workflow.forbiddenSkippedJobs ?? []) {
    const skipped = list.find((job) => job.name === forbidden && job.conclusion === "skipped");
    if (skipped) {
      missing.push(`${forbidden} (skipped)`);
    }
  }

  return { ok: missing.length === 0, missing };
}

/**
 * Evaluate all runs of `workflow` for exact `sha`.
 *
 * Fail-closed rules:
 * - No run for `sha` -> fail (`missing`).
 * - Latest run not completed -> fail (`in_progress`).
 * - Latest run concluded anything other than `success` -> fail (`failed`).
 * - A passing partial `workflow_dispatch` (e.g., single component or wrong
 *   tier) cannot satisfy the gate or clear an earlier failure; only a full run
 *   with no subsequent failing/in-progress run passes.
 */
export function evaluateWorkflowRunsForSha(workflow, sha, runs, getRunJobs) {
  const matching = (Array.isArray(runs) ? runs : []).filter((run) => run?.head_sha === sha);
  if (matching.length === 0) {
    return {
      ok: false,
      state: "missing",
      run: null,
      reason: `no ${workflow.file} run found for ${sha}`,
    };
  }

  const sorted = sortRunsNewestFirst(matching);
  let lastPartialMissing = [];

  for (const run of sorted) {
    if (run.status !== "completed") {
      return {
        ok: false,
        state: "in_progress",
        run,
        reason: `latest ${workflow.file} run #${run.run_number} (${run.id}) for ${sha} is ${run.status}, not completed`,
      };
    }
    if (run.conclusion !== "success") {
      return {
        ok: false,
        state: "failed",
        run,
        reason: `latest ${workflow.file} run #${run.run_number} (${run.id}) for ${sha} concluded ${run.conclusion ?? "unknown"} (expected success)`,
      };
    }

    const jobs = getRunJobs(run);
    const full = isFullWorkflowRun(workflow, jobs);
    if (full.ok) {
      return {
        ok: true,
        state: "success",
        run,
        reason: `${workflow.file} run #${run.run_number} (${run.id}) passed all required jobs on ${sha}`,
      };
    }
    lastPartialMissing = full.missing;
  }

  return {
    ok: false,
    state: "partial",
    run: sorted[0],
    reason: `no full ${workflow.file} run succeeded for ${sha}; latest passing run #${sorted[0].run_number} (${sorted[0].id}) missed required jobs (${lastPartialMissing.join(", ")})`,
  };
}

/**
 * Evaluate required workflows across `commitSha` and optional `fallbackSha`.
 *
 * Rules:
 * - Both Nightly and Deep must pass on the SAME commit SHA.
 * - Any failed or in-progress run directly on `commitSha` fails immediately
 *   (never masked by a green `fallbackSha`).
 * - Falls back to `fallbackSha` only when allowed and `commitSha` did not
 *   already satisfy all required workflows.
 */
export function evaluateReleaseValidation(
  { commitSha, fallbackSha, reason },
  fetchRuns,
  fetchRunJobs,
  workflows = REQUIRED_WORKFLOWS,
) {
  const directResults = workflows.map((workflow) => ({
    workflow,
    result: evaluateWorkflowRunsForSha(
      workflow,
      commitSha,
      fetchRuns(workflow, commitSha),
      (run) => fetchRunJobs(workflow, run),
    ),
  }));

  const directBlocking = directResults.filter(
    ({ result }) => result.state === "failed" || result.state === "in_progress",
  );
  if (directBlocking.length > 0) {
    return {
      ok: false,
      validatedSha: null,
      results: directResults,
      reason: directBlocking.map(({ result }) => result.reason).join("; "),
    };
  }

  if (directResults.every(({ result }) => result.ok)) {
    return {
      ok: true,
      validatedSha: commitSha,
      results: directResults,
      reason: `all required validation workflows passed directly on ${commitSha}`,
    };
  }

  if (!fallbackSha) {
    const failures = directResults
      .filter(({ result }) => !result.ok)
      .map(({ result }) => result.reason);
    return {
      ok: false,
      validatedSha: null,
      results: directResults,
      reason: `${failures.join("; ")} (parent fallback refused: ${reason})`,
    };
  }

  const fallbackResults = workflows.map((workflow) => ({
    workflow,
    result: evaluateWorkflowRunsForSha(
      workflow,
      fallbackSha,
      fetchRuns(workflow, fallbackSha),
      (run) => fetchRunJobs(workflow, run),
    ),
  }));

  if (fallbackResults.every(({ result }) => result.ok)) {
    return {
      ok: true,
      validatedSha: fallbackSha,
      results: fallbackResults,
      reason: `all required validation workflows passed on pre-release commit ${fallbackSha} (${reason})`,
    };
  }

  const failures = fallbackResults
    .filter(({ result }) => !result.ok)
    .map(({ result }) => result.reason);
  return {
    ok: false,
    validatedSha: null,
    results: fallbackResults,
    reason: failures.join("; "),
  };
}

/**
 * Decide whether a `push` to `main` would trigger Release Please to tag a
 * release (as opposed to merely opening/updating the pending release PR).
 */
export function selectPushReleaseTargets({ pushAfter, pushChangedFiles, pendingMergedPrs }) {
  const mergedPrs = Array.isArray(pendingMergedPrs) ? pendingMergedPrs : [];
  const changedFiles = Array.isArray(pushChangedFiles) ? pushChangedFiles : [];
  const manifestChanged = changedFiles.includes(".release-please-manifest.json");

  if (mergedPrs.length === 0 && !manifestChanged) {
    return { shouldGate: false, targets: [] };
  }

  const targets = [];
  const seen = new Set();
  const addTarget = (sha) => {
    if (!sha || seen.has(sha)) return;
    seen.add(sha);
    targets.push(sha);
  };

  for (const pr of mergedPrs) {
    if (!pr.mergeCommitSha) {
      throw new Error(
        `merged autorelease: pending PR #${pr.number} ("${pr.title ?? ""}") is missing merge_commit_sha`,
      );
    }
    addTarget(pr.mergeCommitSha);
  }
  if (manifestChanged) {
    if (!pushAfter) {
      throw new Error("missing PUSH_AFTER for push modifying .release-please-manifest.json");
    }
    addTarget(pushAfter);
  }

  return { shouldGate: true, targets };
}

function runCommand(cmd, args, cwd) {
  return execFileSync(cmd, args, {
    cwd,
    encoding: "utf8",
    maxBuffer: MAX_BUFFER,
  }).trim();
}

function parseNdjson(text) {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => JSON.parse(line));
}

function gitInspectCommit(sha, cwd) {
  const header = runCommand("git", ["show", "-s", "--format=%s%n%P", sha], cwd);
  const [subject = "", parentsLine = ""] = header.split(/\r?\n/);
  const parents = parentsLine.trim() ? parentsLine.trim().split(/\s+/) : [];
  let changedFiles = [];
  if (parents.length > 0) {
    const diffOut = runCommand(
      "git",
      ["diff", "--no-renames", "--name-only", parents[0], sha],
      cwd,
    );
    changedFiles = diffOut ? diffOut.split(/\r?\n/).filter(Boolean) : [];
  }
  return { sha, subject, parents, changedFiles };
}

function gitReadCargoToml(sha, cwd) {
  return runCommand("git", ["show", `${sha}:Cargo.toml`], cwd);
}

function gitIsAncestor(ancestorSha, descendantSha, cwd) {
  try {
    execFileSync("git", ["merge-base", "--is-ancestor", ancestorSha, descendantSha], {
      cwd,
      stdio: "ignore",
    });
    return true;
  } catch (error) {
    if (error.status === 1) return false;
    throw error;
  }
}

function gitInspectPr(baseSha, headSha, cwd) {
  const isBaseAncestor = gitIsAncestor(baseSha, headSha, cwd);
  if (!isBaseAncestor) {
    return { isBaseAncestor: false, changedFiles: [], commits: [] };
  }
  const diffOut = runCommand(
    "git",
    ["diff", "--no-renames", "--name-only", baseSha, headSha],
    cwd,
  );
  const changedFiles = diffOut ? diffOut.split(/\r?\n/).filter(Boolean) : [];
  const logOut = runCommand("git", ["log", "--format=%H%x1f%s", `${baseSha}..${headSha}`], cwd);
  const commits = logOut
    ? logOut
        .split(/\r?\n/)
        .filter(Boolean)
        .map((line) => {
          const [sha, subject = ""] = line.split("\x1f");
          return { sha, subject };
        })
    : [];
  return { isBaseAncestor: true, changedFiles, commits };
}

function gitPushChangedFiles(pushBefore, pushAfter, cwd) {
  if (pushBefore && !/^0+$/.test(pushBefore)) {
    const out = runCommand(
      "git",
      ["diff", "--no-renames", "--name-only", pushBefore, pushAfter],
      cwd,
    );
    return out ? out.split(/\r?\n/).filter(Boolean) : [];
  }
  const out = runCommand(
    "git",
    ["diff-tree", "--no-commit-id", "--no-renames", "--name-only", "-r", pushAfter],
    cwd,
  );
  return out ? out.split(/\r?\n/).filter(Boolean) : [];
}

function ghFetchWorkflowRuns(repo, workflow, sha, cwd) {
  const jq =
    ".workflow_runs[] | {id, run_number, run_attempt, event, status, conclusion, head_sha, html_url, created_at}";
  const raw = runCommand(
    "gh",
    [
      "api",
      "--paginate",
      `repos/${repo}/actions/workflows/${workflow.file}/runs?head_sha=${sha}&per_page=100`,
      "--jq",
      jq,
    ],
    cwd,
  );
  return parseNdjson(raw);
}

function ghFetchRunJobs(repo, run, cwd) {
  const attempt = run.run_attempt || 1;
  const jq = ".jobs[] | {name, status, conclusion}";
  const raw = runCommand(
    "gh",
    [
      "api",
      "--paginate",
      `repos/${repo}/actions/runs/${run.id}/attempts/${attempt}/jobs?per_page=100`,
      "--jq",
      jq,
    ],
    cwd,
  );
  return parseNdjson(raw);
}

function ghFetchPendingMergedPrs(repo, cwd) {
  const jq =
    ".[] | select(.pull_request != null and .pull_request.merged_at != null) | {number, title}";
  const raw = runCommand(
    "gh",
    [
      "api",
      "--paginate",
      `repos/${repo}/issues?state=closed&labels=autorelease%3A%20pending&per_page=100`,
      "--jq",
      jq,
    ],
    cwd,
  );
  const candidates = parseNdjson(raw);
  const merged = [];
  for (const item of candidates) {
    const pr = JSON.parse(
      runCommand("gh", ["api", `repos/${repo}/pulls/${item.number}`], cwd),
    );
    if (pr.merged_at && pr.base?.ref === "main") {
      merged.push({
        number: pr.number,
        title: pr.title,
        mergeCommitSha: pr.merge_commit_sha ?? null,
      });
    }
  }
  return merged;
}

function appendStepSummary(lines) {
  if (!process.env.GITHUB_STEP_SUMMARY) return;
  appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${lines.join("\n")}\n`);
}

function validateTarget(targetLabel, candidates, repo, cwd) {
  const outcome = evaluateReleaseValidation(
    candidates,
    (workflow, sha) => ghFetchWorkflowRuns(repo, workflow, sha, cwd),
    (_workflow, run) => ghFetchRunJobs(repo, run, cwd),
  );

  const summaryLines = [
    `### Release validation gate (${targetLabel})`,
    "",
    `- Target commit: \`${candidates.commitSha}\``,
    candidates.fallbackSha
      ? `- Allowed pre-release fallback: \`${candidates.fallbackSha}\` (${candidates.reason})`
      : `- Parent fallback: disallowed (${candidates.reason})`,
    `- Verdict: **${outcome.ok ? "PASS" : "BLOCKED"}**`,
    "",
  ];
  for (const { workflow, result } of outcome.results) {
    const runLink = result.run?.html_url ? ` (${result.run.html_url})` : "";
    summaryLines.push(`- \`${workflow.file}\`: ${result.state} — ${result.reason}${runLink}`);
  }
  if (!outcome.ok) {
    const targetSha = candidates.fallbackSha ?? candidates.commitSha;
    summaryLines.push(
      "",
      `Run missing or failing full validation on \`${targetSha}\` before releasing:`,
      "```sh",
      "gh workflow run nightly.yml --ref main",
      "gh workflow run deep.yml --ref main",
      "```",
    );
  }
  appendStepSummary(summaryLines);

  if (!outcome.ok) {
    throw new Error(`release validation gate failed for ${targetLabel}: ${outcome.reason}`);
  }
  console.log(`release validation gate passed for ${targetLabel}: ${outcome.reason}`);
}

function parseArgs(argv) {
  let mode = null;
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === "--mode") {
      mode = argv[i + 1] ?? null;
      i += 1;
    } else {
      throw new Error(`unknown argument "${argv[i]}"`);
    }
  }
  if (!["pr", "push", "commit"].includes(mode)) {
    throw new Error('missing or invalid --mode (expected "pr", "push", or "commit")');
  }
  return { mode };
}

function main() {
  const { mode } = parseArgs(process.argv.slice(2));
  const cwd = resolve(process.env.RELEASE_SOURCE_DIR || ".");
  const repo = process.env.GITHUB_REPOSITORY;
  if (!repo) {
    throw new Error("missing GITHUB_REPOSITORY");
  }

  if (mode === "pr") {
    const baseSha = process.env.PR_BASE_SHA;
    const headSha = process.env.PR_HEAD_SHA;
    if (!baseSha || !headSha) {
      throw new Error("missing PR_BASE_SHA or PR_HEAD_SHA");
    }
    const allowlist = buildReleaseMetadataAllowlist(gitReadCargoToml(baseSha, cwd));
    const prInfo = gitInspectPr(baseSha, headSha, cwd);
    const candidates = resolveValidationCandidatesForPr(baseSha, headSha, prInfo, allowlist);
    validateTarget(`release PR ${headSha.slice(0, 8)} on ${baseSha.slice(0, 8)}`, candidates, repo, cwd);
    return;
  }

  if (mode === "commit") {
    const releaseSha = process.env.RELEASE_SHA;
    if (!releaseSha) {
      throw new Error("missing RELEASE_SHA");
    }
    const allowlist = buildReleaseMetadataAllowlist(gitReadCargoToml(releaseSha, cwd));
    const candidates = resolveValidationCandidatesForCommit(
      releaseSha,
      (sha) => gitInspectCommit(sha, cwd),
      allowlist,
    );
    validateTarget(`commit ${releaseSha.slice(0, 8)}`, candidates, repo, cwd);
    return;
  }

  if (mode === "push") {
    const pushBefore = process.env.PUSH_BEFORE || "";
    const pushAfter = process.env.PUSH_AFTER;
    if (!pushAfter) {
      throw new Error("missing PUSH_AFTER");
    }
    const pushChangedFiles = gitPushChangedFiles(pushBefore, pushAfter, cwd);
    const pendingMergedPrs = ghFetchPendingMergedPrs(repo, cwd);
    const { shouldGate, targets } = selectPushReleaseTargets({
      pushAfter,
      pushChangedFiles,
      pendingMergedPrs,
    });

    if (!shouldGate) {
      const msg =
        "Not a release push (no merged autorelease: pending PRs targeting main and .release-please-manifest.json unchanged); allowing Release Please to maintain the open release PR.";
      console.log(msg);
      appendStepSummary([`### Release validation gate (push \`${pushAfter.slice(0, 8)}\`)`, "", msg]);
      return;
    }

    for (const targetSha of targets) {
      const allowlist = buildReleaseMetadataAllowlist(gitReadCargoToml(targetSha, cwd));
      const candidates = resolveValidationCandidatesForCommit(
        targetSha,
        (sha) => gitInspectCommit(sha, cwd),
        allowlist,
      );
      validateTarget(`push release target ${targetSha.slice(0, 8)}`, candidates, repo, cwd);
    }
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    main();
  } catch (error) {
    console.error(`error: ${error.message}`);
    process.exit(1);
  }
}

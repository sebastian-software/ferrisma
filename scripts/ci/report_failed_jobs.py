#!/usr/bin/env python3
"""Open, update, or close GitHub issues for jobs of a nightly or deep run.

Engine ADR-0027, amendment 2026-11-17 (owner decision D5) and 2026-12-16:
a red job of the nightly or the deep tier opens an issue titled
`<Tier>: <job name> failed`, or updates the open issue of exactly that title,
with the failing test names the job's log shows and the link to the job and
the run. When that job later succeeds in the same tier, its open issue is
closed automatically.

- Jobs are those of the run attempt (`gh api .../runs/ID/attempts/N/jobs`)
  whose conclusion is failure, cancelled or timed_out. An aggregating job
  (a gate, "Checks passed", this report) fails whenever a job it waits for
  fails, so it is reported only when no other job failed: then its own
  failure is the finding.
- Failing tests are read from the job log: libtest's `test NAME ... FAILED`,
  cargo's `error: test failed, to rerun pass ...`, unittest's
  `FAIL: test (case)` / `ERROR: ...`, and a partition's `N tests selected`
  problems (`cargo xtask partition`). Without them, the issue quotes the last
  lines before the failing step's `##[error]` (a tool's own message, such
  as a partition record problem). A log that cannot be fetched (a cancelled
  job may have none) is said so in the issue.
- Open issues are matched by exact title through the REST API (all pages),
  not by search, so a new issue is not opened beside an unindexed one.
- Deduplication: each issue body and comment carries a deterministic
  fingerprint (`sha` + normalized failure signature). If an open issue's
  latest recorded failure signature already matches (or, for legacy issues
  without a marker, the same commit was already reported), no repeat comment
  is posted; if multiple open issues share the exact same title, the oldest
  stays canonical and duplicates are closed.
- Auto-close: any job in the run whose conclusion is `success` (and not
  ignored) closes open issues matching `<Tier>: <job name> failed` with a
  comment naming the passing job, run, and commit. Skipped or unexecuted
  jobs never close issues.
- `--ignore-job REGEX` leaves out jobs that report and never block (the
  Clippy canary); `--strip-prefix` removes the calling job's name from the
  titles when the run is a caller of nightly.yml (deep.yml).

--dry-run prints what would be opened, commented, skipped, or closed and
writes nothing; it is how the reporter is tested against a past run:

    python3 scripts/ci/report_failed_jobs.py --repo OWNER/NAME --run-id ID --tier Nightly --dry-run
"""

import argparse
import hashlib
import json
import re
import subprocess
import sys

FAILED = {"failure", "cancelled", "timed_out"}
AGGREGATORS = re.compile(r"(^|/ )(gate|.*Checks passed|Report failed jobs|.*Report the nightly failure)$")
TIMESTAMP = re.compile(r"^\d{4}-\d\d-\d\dT[0-9:.]+Z ")
ANSI = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
PATTERNS = [
    re.compile(r"^test (?P<name>\S.*?) \.\.\. FAILED$"),
    re.compile(r"error: test failed, to rerun pass `(?P<name>[^`]+)`"),
    re.compile(r"^(?:FAIL|ERROR): (?P<name>\S+ \([^)]*\))$"),
    re.compile(r"^(?P<name>(?:lib|doc|(?:bin|test|example|bench):\S+): \d+ tests selected, \d+ reported)$"),
]
FINGERPRINT_MARKER = re.compile(
    r"<!-- ci-failure-fingerprint: sha=(?P<sha>\S+) sig=(?P<sig>[0-9a-f]+) -->"
)
COMMIT_LINE = re.compile(r"^- Commit: `(?P<sha>[^`]+)`", re.MULTILINE)
SANITIZER_PID = re.compile(r"==\d+==")
HEX_ADDRESS = re.compile(r"\b0x[0-9a-fA-F]{6,}\b")
LIMIT = 50
MAX_CONTEXT_LINE = 500


def gh(*args, text=True, input_text=None):
    return subprocess.run(
        ["gh", *args],
        input=input_text,
        stdout=subprocess.PIPE,
        text=text,
        check=True,
    ).stdout


def failing_tests(log):
    """The failing test names of a job log, in order, without repeats."""
    found = []
    for line in log.splitlines():
        line = ANSI.sub("", TIMESTAMP.sub("", line)).rstrip()
        for pattern in PATTERNS:
            match = pattern.search(line)
            if match and match["name"] not in found:
                found.append(match["name"])
    return found


def truncate_line(line, max_len=MAX_CONTEXT_LINE):
    if len(line) <= max_len:
        return line
    return f"{line[:max_len]} ... [truncated, {len(line)} chars total]"


def error_context(log, lines=6, max_line_len=MAX_CONTEXT_LINE):
    """The last lines before the first failing step's `##[error]` line."""
    seen = []
    for line in log.splitlines():
        line = ANSI.sub("", TIMESTAMP.sub("", line)).rstrip()
        if line.startswith("##[error]"):
            return [truncate_line(item, max_line_len) for item in seen[-lines:]]
        if line and not line.startswith("##[") and not line.startswith("[command]"):
            seen.append(line)
    return []


def failed_jobs(jobs, ignore=None):
    """The jobs to report: failed ones, aggregators only if nothing else failed."""
    failed = [job for job in jobs if job.get("conclusion") in FAILED and not (ignore and ignore.search(job["name"]))]
    real = [job for job in failed if not AGGREGATORS.search(job["name"])]
    return real or failed


def succeeded_jobs(jobs, ignore=None):
    """The jobs that ran and succeeded in this attempt (excluding ignored jobs)."""
    return [job for job in jobs if job.get("conclusion") == "success" and not (ignore and ignore.search(job["name"]))]


def title(tier, job, strip=""):
    name = job["name"]
    if strip and name.startswith(strip):
        name = name[len(strip):]
    return f"{tier}: {name} failed"


def normalize_context_line(line):
    """Mask volatile sanitizer PIDs and hex addresses so repeated runs match."""
    return HEX_ADDRESS.sub("0xADDR", SANITIZER_PID.sub("==PID==", line))


def failure_signature(conclusion, tests, log_error, context=()):
    """Deterministic digest of a job failure's root signal."""
    if log_error:
        payload = ["log_error", conclusion, str(log_error)]
    elif tests:
        payload = ["tests", conclusion, sorted(tests)]
    elif context:
        payload = ["context", conclusion, [normalize_context_line(line) for line in context]]
    else:
        payload = ["empty", conclusion]
    raw = json.dumps(payload, separators=(",", ":")).encode("utf-8")
    return hashlib.sha256(raw).hexdigest()[:16]


def combined_signature(job_signatures):
    """Combine one or more `(job_name, signature)` pairs deterministically."""
    if len(job_signatures) == 1:
        return job_signatures[0][1]
    raw = json.dumps(sorted(job_signatures), separators=(",", ":")).encode("utf-8")
    return hashlib.sha256(raw).hexdigest()[:16]


def is_duplicate_report(head_sha, sig, texts):
    """True when an open issue already reports this commit or latest failure signature."""
    seen_shas = set()
    marker_sigs = []
    for text in texts:
        if not text:
            continue
        for match in FINGERPRINT_MARKER.finditer(text):
            seen_shas.add(match["sha"])
            marker_sigs.append(match["sig"])
        for match in COMMIT_LINE.finditer(text):
            seen_shas.add(match["sha"])
    last_sig = marker_sigs[-1] if marker_sigs else None
    if last_sig is not None:
        return last_sig == sig
    return head_sha in seen_shas


def body(tier, job, run, tests, log_error, context=()):
    sig = failure_signature(job["conclusion"], tests, log_error, context)
    lines = [
        f"The {tier.lower()} job **{job['name']}** ended with `{job['conclusion']}`.",
        "",
        f"- Job: {job['html_url']}",
        f"- Run: {run['html_url']} (attempt {run['run_attempt']}, `{run['event']}`)",
        f"- Commit: `{run['head_sha']}` on `{run['head_branch']}`",
        "",
    ]
    if log_error:
        lines.append(f"The job log could not be read ({log_error}); see the job link.")
    elif tests:
        shown = tests[:LIMIT]
        lines.append(f"Failing tests in the log ({len(tests)}" + (f", first {LIMIT}" if len(tests) > LIMIT else "") + "):")
        lines.append("")
        lines += [f"- `{name}`" for name in shown]
    else:
        lines.append("The log names no failing test (a build, setup or tool step failed, or the job was "
                     "cancelled); see the job link.")
        if context:
            lines += ["", "The last lines before the error:", "", "```", *context, "```"]
    lines += [
        "",
        "Opened by the failure report of engine ADR-0027 (amendment 2026-11-17, decision D5).",
        f"<!-- ci-failure-fingerprint: sha={run['head_sha']} sig={sig} -->",
    ]
    return "\n".join(lines) + "\n"


def recovery_body(tier, job, run):
    lines = [
        f"The {tier.lower()} job **{job['name']}** succeeded again.",
        "",
        f"- Job: {job['html_url']}",
        f"- Run: {run['html_url']} (attempt {run['run_attempt']}, `{run['event']}`)",
        f"- Commit: `{run['head_sha']}` on `{run['head_branch']}`",
        "",
        "Closed automatically by the failure report of engine ADR-0027 (decision D5).",
    ]
    return "\n".join(lines) + "\n"


class GitHub:
    def __init__(self, repo):
        self.repo = repo

    def run(self, run_id):
        return json.loads(gh("api", f"repos/{self.repo}/actions/runs/{run_id}"))

    def jobs(self, run_id, attempt):
        pages = gh("api", "--paginate", f"repos/{self.repo}/actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100",
                   "--jq", ".jobs[]")
        return [json.loads(line) for line in pages.splitlines() if line.strip()]

    def log(self, job_id):
        # Recent gh versions refuse to print a response with terminal escape
        # sequences (colored cargo output) without --allow-escape-sequences;
        # older ones do not know the flag.
        path = f"repos/{self.repo}/actions/jobs/{job_id}/logs"
        try:
            raw = gh("api", "--allow-escape-sequences", path, text=False)
        except subprocess.CalledProcessError:
            raw = gh("api", path, text=False)
        return raw.decode("utf-8", "replace")

    def open_issues(self):
        pages = gh("api", "--paginate", f"repos/{self.repo}/issues?state=open&per_page=100",
                   "--jq", '.[] | select(.pull_request == null) | {number, title, body: (.body // "")}')
        return [json.loads(line) for line in pages.splitlines() if line.strip()]

    def issue_comments(self, number):
        pages = gh("api", "--paginate", f"repos/{self.repo}/issues/{number}/comments?per_page=100",
                   "--jq", ".[].body | @json")
        return [json.loads(line) for line in pages.splitlines() if line.strip()]

    def comment(self, number, text):
        gh("issue", "comment", str(number), "--repo", self.repo, "--body-file", "-", input_text=text)

    def create(self, issue_title, text):
        gh("issue", "create", "--repo", self.repo, "--title", issue_title, "--body-file", "-", input_text=text)

    def close(self, number, text, reason="completed"):
        self.comment(number, text)
        gh("issue", "close", str(number), "--repo", self.repo, "--reason", reason)


def group_body(tier, entries, run, sig):
    """Build one issue/comment body for one or more failed jobs sharing a normalized title."""
    if len(entries) == 1:
        job, tests, log_error, context = entries[0]
        return body(tier, job, run, tests, log_error, context)
    lines = [
        f"Multiple {tier.lower()} jobs mapped to this title failed:",
        "",
    ]
    for job, _, _, _ in entries:
        lines.append(f"- Job: **{job['name']}** (`{job['conclusion']}`): {job['html_url']}")
    lines += [
        f"- Run: {run['html_url']} (attempt {run['run_attempt']}, `{run['event']}`)",
        f"- Commit: `{run['head_sha']}` on `{run['head_branch']}`",
        "",
    ]
    all_tests = []
    for _, tests, _, _ in entries:
        for name in tests:
            if name not in all_tests:
                all_tests.append(name)
    if all_tests:
        shown = all_tests[:LIMIT]
        lines.append(
            f"Failing tests in the log ({len(all_tests)}"
            + (f", first {LIMIT}" if len(all_tests) > LIMIT else "")
            + "):"
        )
        lines.append("")
        lines += [f"- `{name}`" for name in shown]
    for job, tests, log_error, context in entries:
        if log_error:
            lines += ["", f"Job **{job['name']}** log could not be read ({log_error}); see the job link."]
        elif not tests and context:
            lines += ["", f"The last lines before the error in **{job['name']}**:", "", "```", *context, "```"]
    lines += [
        "",
        "Opened by the failure report of engine ADR-0027 (amendment 2026-11-17, decision D5).",
        f"<!-- ci-failure-fingerprint: sha={run['head_sha']} sig={sig} -->",
    ]
    return "\n".join(lines) + "\n"


def report(api, run_id, attempt, tier, dry_run, out=sys.stdout, ignore=None, strip=""):
    """Report failed jobs and auto-close recovered job issues for one run attempt."""
    run = api.run(run_id)
    attempt = attempt or run["run_attempt"]
    run["run_attempt"] = attempt
    ignore_re = re.compile(ignore) if ignore else None
    all_jobs = api.jobs(run_id, attempt)
    failed = failed_jobs(all_jobs, ignore_re)
    succeeded = succeeded_jobs(all_jobs, ignore_re)
    # Exclude every non-ignored failed job (including suppressed aggregators)
    # from auto-closing so a passing sibling under the same normalized title
    # cannot close an issue while a matching job failed.
    all_failed_titles = {
        title(tier, job, strip)
        for job in all_jobs
        if job.get("conclusion") in FAILED and not (ignore_re and ignore_re.search(job["name"]))
    }

    issues_by_title = {}
    for issue in api.open_issues():
        issues_by_title.setdefault(issue["title"], []).append(issue)
    for matches in issues_by_title.values():
        matches.sort(key=lambda item: item["number"])

    grouped_failed = {}
    for job in failed:
        issue_title = title(tier, job, strip)
        grouped_failed.setdefault(issue_title, []).append(job)

    actions = []
    closed_duplicates = set()
    for issue_title, group_jobs in grouped_failed.items():
        entries = []
        sigs = []
        all_tests = []
        for job in group_jobs:
            log_error, context = None, []
            try:
                log = api.log(job["id"])
                tests, context = failing_tests(log), error_context(log)
            except subprocess.CalledProcessError as error:
                tests, log_error = [], f"exit {error.returncode}"
            entries.append((job, tests, log_error, context))
            sigs.append((job["name"], failure_signature(job["conclusion"], tests, log_error, context)))
            for name in tests:
                if name not in all_tests:
                    all_tests.append(name)
        sig = combined_signature(sigs)
        text = group_body(tier, entries, run, sig)
        matches = issues_by_title.get(issue_title, [])
        if matches:
            canonical = matches[0]
            number = canonical["number"]
            existing_texts = [canonical.get("body", "")]
            existing_texts.extend(api.issue_comments(number))
            if is_duplicate_report(run["head_sha"], sig, existing_texts):
                actions.append(("skip", issue_title, number, all_tests))
                print(
                    f"{'Would skip' if dry_run else 'Skip'} duplicate on #{number}: "
                    f"{issue_title} ({len(all_tests)} failing tests)",
                    file=out,
                )
            else:
                actions.append(("comment", issue_title, number, all_tests))
                print(
                    f"{'Would ' if dry_run else ''}comment on #{number}: {issue_title} ({len(all_tests)} failing tests)",
                    file=out,
                )
                if dry_run:
                    print("".join(f"    {line}\n" for line in text.splitlines()), file=out)
                else:
                    api.comment(number, text)
            for dup in matches[1:]:
                dup_number = dup["number"]
                if dup_number in closed_duplicates:
                    continue
                closed_duplicates.add(dup_number)
                dup_text = f"Duplicate of #{number}; tracking this failure there.\n"
                actions.append(("close_duplicate", issue_title, dup_number, []))
                print(
                    f"{'Would ' if dry_run else ''}close duplicate #{dup_number} (of #{number}): {issue_title}",
                    file=out,
                )
                if not dry_run:
                    api.close(dup_number, dup_text, reason="not planned")
        else:
            actions.append(("create", issue_title, None, all_tests))
            print(f"{'Would ' if dry_run else ''}open: {issue_title} ({len(all_tests)} failing tests)", file=out)
            if dry_run:
                print("".join(f"    {line}\n" for line in text.splitlines()), file=out)
            else:
                api.create(issue_title, text)

    closed_titles = set()
    for job in succeeded:
        issue_title = title(tier, job, strip)
        if issue_title in all_failed_titles or issue_title in closed_titles:
            continue
        matches = issues_by_title.get(issue_title, [])
        if not matches:
            continue
        closed_titles.add(issue_title)
        text = recovery_body(tier, job, run)
        for match in matches:
            number = match["number"]
            actions.append(("close", issue_title, number, []))
            print(f"{'Would ' if dry_run else ''}close #{number}: {issue_title}", file=out)
            if dry_run:
                print("".join(f"    {line}\n" for line in text.splitlines()), file=out)
            else:
                api.close(number, text, reason="completed")

    if not failed:
        print(f"No failed job in run {run_id}, attempt {attempt}.", file=out)
    return actions


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--repo", required=True, help="OWNER/NAME")
    parser.add_argument("--run-id", required=True, type=int)
    parser.add_argument("--attempt", type=int, help="run attempt (default: the run's latest)")
    parser.add_argument("--tier", required=True, choices=["Nightly", "Deep"], help="issue title prefix")
    parser.add_argument("--ignore-job", metavar="REGEX", help="leave out the jobs whose names match")
    parser.add_argument("--strip-prefix", default="", help="remove this prefix of job names from the titles")
    parser.add_argument("--dry-run", action="store_true", help="print the issues and comments, write nothing")
    args = parser.parse_args()
    report(GitHub(args.repo), args.run_id, args.attempt, args.tier, args.dry_run, ignore=args.ignore_job,
           strip=args.strip_prefix)


if __name__ == "__main__":
    main()

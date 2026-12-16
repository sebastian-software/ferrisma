#!/usr/bin/env python3
"""Unit tests of scripts/ci/report_failed_jobs.py: python3 -I scripts/ci/test_report_failed_jobs.py"""

import io
from pathlib import Path
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))

import report_failed_jobs as report  # noqa: E402

LOG = """\
2026-11-17T10:47:00.3175290Z running 3 tests
2026-11-17T10:47:00.3175290Z test wp2::a_matches ... ok
2026-11-17T10:47:00.3175290Z test wp2::b_matches ... FAILED
2026-11-17T10:47:00.3175290Z test src/lib.rs - f (line 3) ... FAILED
2026-11-17T10:47:00.3175290Z failures:
2026-11-17T10:47:00.3175290Z     wp2::b_matches
2026-11-17T10:47:00.3175290Z test wp2::b_matches ... FAILED
2026-11-17T10:47:00.3175290Z \x1b[1m\x1b[91merror\x1b[0m: test failed, to rerun pass `--test wp2_header`
2026-11-17T10:47:00.3175290Z FAIL: test_deal (__main__.Deal)
2026-11-17T10:47:00.3175290Z ERROR: test_verify (__main__.Verify)
2026-11-17T10:47:00.3175290Z test:wp13_tools: 4 tests selected, 3 reported
2026-11-17T10:47:00.3175290Z test result: FAILED. 1 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out
"""


def job(number, name, conclusion):
    return {"id": number, "name": name, "conclusion": conclusion,
            "html_url": f"https://github.com/o/r/actions/runs/1/job/{number}"}


class FakeApi:
    def __init__(self, jobs, issues=(), logs=None, comments_by_issue=None, head_sha="abc123"):
        self._jobs, self._issues, self._logs = jobs, list(issues), logs or {}
        self._comments_by_issue = dict(comments_by_issue or {})
        self._head_sha = head_sha
        self.created, self.comments, self.closed = [], [], []

    def run(self, run_id):
        return {"html_url": f"https://github.com/o/r/actions/runs/{run_id}", "run_attempt": 2,
                "event": "schedule", "head_sha": self._head_sha, "head_branch": "main"}

    def jobs(self, run_id, attempt):
        self.attempt = attempt
        return self._jobs

    def log(self, job_id):
        if job_id not in self._logs:
            raise subprocess.CalledProcessError(1, ["gh"])
        return self._logs[job_id]

    def open_issues(self):
        return self._issues

    def issue_comments(self, number):
        return list(self._comments_by_issue.get(number, []))

    def comment(self, number, text):
        self.comments.append((number, text))

    def create(self, title, text):
        self.created.append((title, text))

    def close(self, number, text, reason="completed"):
        self.closed.append((number, reason, text))


class Extraction(unittest.TestCase):
    def test_failing_tests_of_a_log(self):
        self.assertEqual(report.failing_tests(LOG), [
            "wp2::b_matches", "src/lib.rs - f (line 3)", "--test wp2_header", "test_deal (__main__.Deal)",
            "test_verify (__main__.Verify)", "test:wp13_tools: 4 tests selected, 3 reported"])

    def test_the_lines_before_the_error(self):
        log = ("2026-11-17T10:00:00.0000000Z ##[group]Run python3 tools/partition.py verify\n"
               "2026-11-17T10:00:00.0000000Z python3 tools/partition.py verify\n"
               "2026-11-17T10:00:00.0000000Z ##[endgroup]\n"
               "2026-11-17T10:00:01.0000000Z darwin-arm64-asan-ubsan: partitions [3] of 3\n"
               "2026-11-17T10:00:01.0000000Z ##[error]Process completed with exit code 1.\n"
               "2026-11-17T10:00:02.0000000Z later\n")
        self.assertEqual(report.error_context(log), ["python3 tools/partition.py verify",
                                                     "darwin-arm64-asan-ubsan: partitions [3] of 3"])
        self.assertEqual(report.error_context("no error here\n"), [])
        api = FakeApi([job(1, "x / Oracle partitions complete", "failure")], logs={1: log})
        actions = report.report(api, 5, None, "Nightly", dry_run=False, out=io.StringIO())
        self.assertEqual(actions[0][3], [])
        self.assertIn("darwin-arm64-asan-ubsan: partitions [3] of 3\n```", api.created[0][1])

    def test_a_green_log_names_nothing(self):
        self.assertEqual(report.failing_tests("test a ... ok\ntest result: ok. 1 passed; 0 failed;\n"), [])

    def test_oversized_context_lines_are_truncated(self):
        huge = "[" + ", ".join(["68"] * 50000) + "]"
        log = (
            "2026-12-13T07:35:59.0000000Z Output of `std::fmt::Debug`:\n"
            f"2026-12-13T07:35:59.1000000Z \t{huge}\n"
            "2026-12-13T07:36:00.0000000Z Error: Fuzz target exited with exit status: 70\n"
            "2026-12-13T07:36:00.1000000Z ##[error]Process completed with exit code 1.\n"
        )
        ctx = report.error_context(log)
        self.assertEqual(len(ctx), 3)
        self.assertTrue(len(ctx[1]) < report.MAX_CONTEXT_LINE + 60)
        self.assertIn("[truncated,", ctx[1])
        self.assertEqual(ctx[2], "Error: Fuzz target exited with exit status: 70")

    def test_github_passes_body_via_stdin(self):
        calls = []
        original_gh = report.gh
        try:
            def fake_gh(*args, text=True, input_text=None):
                calls.append((args, text, input_text))
                if args[:2] == ("api", "--paginate") and "/comments?" in args[2]:
                    return '"first line\\nsecond line"\n"comment two"\n'
                return ""
            report.gh = fake_gh
            gh_api = report.GitHub("owner/repo")
            gh_api.create("Title", "body text")
            gh_api.comment(42, "comment text")
            gh_api.close(43, "closing text", reason="completed")
            comments = gh_api.issue_comments(44)
        finally:
            report.gh = original_gh
        self.assertEqual(comments, ["first line\nsecond line", "comment two"])
        self.assertEqual(
            calls,
            [
                (("issue", "create", "--repo", "owner/repo", "--title", "Title", "--body-file", "-"), True, "body text"),
                (("issue", "comment", "42", "--repo", "owner/repo", "--body-file", "-"), True, "comment text"),
                (("issue", "comment", "43", "--repo", "owner/repo", "--body-file", "-"), True, "closing text"),
                (("issue", "close", "43", "--repo", "owner/repo", "--reason", "completed"), True, None),
                (("api", "--paginate", "repos/owner/repo/issues/44/comments?per_page=100", "--jq", ".[].body | @json"), True, None),
            ],
        )


class Selection(unittest.TestCase):
    def test_aggregators_only_when_nothing_else_failed(self):
        jobs = [job(1, "families (webp) / webp / WEBP: Oracle (macos-latest, asan-ubsan, 2/4)", "failure"),
                job(2, "families (webp) / webp / WEBP: Checks passed", "failure"),
                job(3, "families (webp) / gate", "failure"), job(4, "gate", "failure"),
                job(5, "families (jxl) / jxl / JXL: Tests (ubuntu-latest, ordinary oracle, 3/4)", "cancelled"),
                job(6, "kernel-bench (ubuntu-24.04)", "success"), job(7, "report", None),
                job(8, "families (avif) / avif / dav1d / AVIF dav1d: parity (macos-15, arm64)", "timed_out")]
        self.assertEqual([entry["id"] for entry in report.failed_jobs(jobs)], [1, 5, 8])
        self.assertEqual([entry["id"] for entry in report.failed_jobs(jobs[1:4] + jobs[5:7])], [2, 3, 4])
        self.assertEqual(report.failed_jobs(jobs[5:7]), [])

    def test_ignored_jobs(self):
        jobs = [job(1, "clippy-canary", "failure"), job(2, "deep / clippy-canary", "failure"),
                job(3, "gate", "failure")]
        ignore = report.re.compile(r"(^|/ )clippy-canary$")
        self.assertEqual([entry["id"] for entry in report.failed_jobs(jobs, ignore)], [3])

    def test_partition_completeness_is_not_an_aggregator(self):
        jobs = [job(1, "families (webp) / webp / WEBP: Oracle partitions complete", "failure"),
                job(2, "families (webp) / gate", "failure")]
        self.assertEqual([entry["id"] for entry in report.failed_jobs(jobs)], [1])


class Reporting(unittest.TestCase):
    def jobs(self):
        return [job(11, "families (jpeg) / jpeg / JPEG: Oracle (macos-latest, 2/3)", "failure"),
                job(12, "fuzz-campaign / jpeg-port decode (macos-15, ASan)", "cancelled"),
                job(13, "gate", "failure")]

    def test_opens_new_and_comments_on_existing_issues_by_exact_title(self):
        issues = [{"number": 7, "title": "Nightly: fuzz-campaign / jpeg-port decode (macos-15, ASan) failed"},
                  {"number": 8, "title": "Nightly: families (jpeg) / jpeg / JPEG: Oracle (macos-latest, 2/3)"},
                  {"number": 9, "title": "Deep: families (jpeg) / jpeg / JPEG: Oracle (macos-latest, 2/3) failed"}]
        api = FakeApi(self.jobs(), issues, {11: LOG})
        actions = report.report(api, 5, None, "Nightly", dry_run=False, out=io.StringIO())
        self.assertEqual(api.attempt, 2)
        self.assertEqual([(kind, number) for kind, _, number, _ in actions], [("create", None), ("comment", 7)])
        (created_title, created_body), = api.created
        self.assertEqual(created_title, "Nightly: families (jpeg) / jpeg / JPEG: Oracle (macos-latest, 2/3) failed")
        self.assertIn("- `wp2::b_matches`", created_body)
        self.assertIn("https://github.com/o/r/actions/runs/1/job/11", created_body)
        self.assertIn("https://github.com/o/r/actions/runs/5 (attempt 2, `schedule`)", created_body)
        (number, comment), = api.comments
        self.assertEqual(number, 7)
        self.assertIn("could not be read (exit 1)", comment)

    def test_dry_run_writes_nothing(self):
        api = FakeApi(self.jobs(), [], {11: LOG})
        out = io.StringIO()
        actions = report.report(api, 5, 1, "Deep", dry_run=True, out=out)
        self.assertEqual(api.attempt, 1)
        self.assertEqual((api.created, api.comments), ([], []))
        self.assertEqual(len(actions), 2)
        self.assertIn("Would open: Deep: families (jpeg) / jpeg / JPEG: Oracle (macos-latest, 2/3) failed", out.getvalue())

    def test_titles_without_the_calling_job(self):
        api = FakeApi([job(1, "deep / families (jxl) / jxl / JXL: Tests (macos-latest, sanitized oracle, 1/6)",
                           "failure")])
        actions = report.report(api, 5, None, "Deep", dry_run=True, out=io.StringIO(), strip="deep / ")
        self.assertEqual(actions[0][1], "Deep: families (jxl) / jxl / JXL: Tests (macos-latest, sanitized oracle, 1/6) failed")

    def test_deep_tier_codec_sanitizer_fuzz_golden_and_compliance_failures(self):
        jobs = [
            job(1, "deep / families (jxl) / jxl-sanitizers / JXL Sanitizers: Linux x86-64 (address)", "failure"),
            job(2, "deep / families (jxl) / gate", "failure"),
            job(3, "deep / families (avif) / avif-sanitizers / AVIF Sanitizers: Linux x86-64 deep (memory + VMAF plan)", "failure"),
            job(4, "deep / families (avif) / avif-fuzztest / AVIF FuzzTest: Linux x86-64", "failure"),
            job(5, "deep / families (avif) / avif-mp4box-golden / AVIF MP4Box Golden: Linux x86-64", "failure"),
            job(6, "deep / families (avif) / avif-compliance-warden / AVIF ComplianceWarden: Linux x86-64", "failure"),
            job(7, "deep / families (avif) / gate", "failure"),
            job(8, "deep / gate", "failure"),
            job(9, "gate", "failure"),
        ]
        api = FakeApi(jobs)
        actions = report.report(api, 42, 1, "Deep", dry_run=True, out=io.StringIO(), strip="deep / ")
        self.assertEqual(
            [title for _, title, _, _ in actions],
            [
                "Deep: families (jxl) / jxl-sanitizers / JXL Sanitizers: Linux x86-64 (address) failed",
                "Deep: families (avif) / avif-sanitizers / AVIF Sanitizers: Linux x86-64 deep (memory + VMAF plan) failed",
                "Deep: families (avif) / avif-fuzztest / AVIF FuzzTest: Linux x86-64 failed",
                "Deep: families (avif) / avif-mp4box-golden / AVIF MP4Box Golden: Linux x86-64 failed",
                "Deep: families (avif) / avif-compliance-warden / AVIF ComplianceWarden: Linux x86-64 failed",
            ],
        )

    def test_a_green_run_reports_nothing(self):
        api = FakeApi([job(1, "gate", "success")])
        out = io.StringIO()
        self.assertEqual(report.report(api, 5, None, "Nightly", dry_run=False, out=out), [])
        self.assertIn("No failed job", out.getvalue())

    def test_long_test_lists_are_cut(self):
        tests = [f"t{number}" for number in range(report.LIMIT + 5)]
        text = report.body("Nightly", job(1, "x", "failure"), FakeApi([]).run(3) | {"run_attempt": 1}, tests, None)
        self.assertIn(f"({report.LIMIT + 5}, first {report.LIMIT})", text)
        self.assertNotIn(f"`t{report.LIMIT}`", text)

    def test_auto_closes_recovered_jobs_and_ignores_skipped_or_other_tier(self):
        jobs = [
            job(1, "families (jxl) / jxl / JXL: Tests (ubuntu-latest, ordinary oracle, nightly 1/4)", "success"),
            job(2, "families (avif) / avif / dav1d / AVIF dav1d: parity", "skipped"),
            job(3, "gate", "success"),
            job(4, "clippy-canary", "success"),
        ]
        issues = [
            {"number": 569, "title": "Nightly: families (jxl) / jxl / JXL: Tests (ubuntu-latest, ordinary oracle, nightly 1/4) failed", "body": ""},
            {"number": 570, "title": "Nightly: families (avif) / avif / dav1d / AVIF dav1d: parity failed", "body": ""},
            {"number": 571, "title": "Deep: families (jxl) / jxl / JXL: Tests (ubuntu-latest, ordinary oracle, nightly 1/4) failed", "body": ""},
            {"number": 572, "title": "Nightly: gate failed", "body": ""},
            {"number": 573, "title": "Nightly: clippy-canary failed", "body": ""},
        ]
        api = FakeApi(jobs, issues)
        out = io.StringIO()
        actions = report.report(
            api, 99, 1, "Nightly", dry_run=False, out=out, ignore=r"(^|/ )clippy-canary$"
        )
        self.assertEqual([(kind, num) for kind, _, num, _ in actions], [("close", 569), ("close", 572)])
        self.assertEqual([num for num, _, _ in api.closed], [569, 572])
        self.assertEqual([reason for _, reason, _ in api.closed], ["completed", "completed"])
        self.assertIn("succeeded again", api.closed[0][2])
        self.assertIn("`abc123`", api.closed[0][2])
        self.assertIn("No failed job", out.getvalue())

    def test_dedup_skips_same_signature_across_commits_and_comments_on_new_signature(self):
        j = job(11, "families (jxl) / jxl / JXL: Tests (1/4)", "failure")
        t = "Nightly: families (jxl) / jxl / JXL: Tests (1/4) failed"
        initial_body = report.body(
            "Nightly",
            j,
            {"html_url": "https://github.com/o/r/actions/runs/1", "run_attempt": 1, "event": "schedule", "head_sha": "sha1", "head_branch": "main"},
            report.failing_tests(LOG),
            None,
        )
        # Same failure signature on a newer commit -> skip comment.
        api_same = FakeApi([j], [{"number": 10, "title": t, "body": initial_body}], {11: LOG}, head_sha="sha2")
        actions_same = report.report(api_same, 2, 1, "Nightly", dry_run=False, out=io.StringIO())
        self.assertEqual([(kind, num) for kind, _, num, _ in actions_same], [("skip", 10)])
        self.assertEqual(api_same.comments, [])

        # Different failing test on a newer commit -> post update comment.
        new_log = "2026-12-16T02:00:00Z test jxl::new_regression ... FAILED\n"
        api_diff = FakeApi([j], [{"number": 10, "title": t, "body": initial_body}], {11: new_log}, head_sha="sha3")
        actions_diff = report.report(api_diff, 3, 1, "Nightly", dry_run=False, out=io.StringIO())
        self.assertEqual([(kind, num) for kind, _, num, _ in actions_diff], [("comment", 10)])
        self.assertEqual(len(api_diff.comments), 1)
        self.assertIn("jxl::new_regression", api_diff.comments[0][1])

        # Legacy issue without fingerprint marker skips repeat on same commit.
        legacy_body = "The nightly job failed.\n\n- Commit: `sha1` on `main`\n"
        api_legacy = FakeApi([j], [{"number": 11, "title": t, "body": legacy_body}], {11: LOG}, head_sha="sha1")
        actions_legacy = report.report(api_legacy, 4, 1, "Nightly", dry_run=False, out=io.StringIO())
        self.assertEqual([(kind, num) for kind, _, num, _ in actions_legacy], [("skip", 11)])
        self.assertEqual(api_legacy.comments, [])

    def test_dedup_normalizes_sanitizer_pid_and_addresses_in_context(self):
        j = job(20, "families (avif) / avif / dav1d / ASan", "failure")
        t = "Nightly: families (avif) / avif / dav1d / ASan failed"
        log1 = (
            "2026-12-15T02:00:00Z ==12345==ERROR: AddressSanitizer: heap-buffer-overflow on address 0x602000000018\n"
            "2026-12-15T02:00:00Z ##[error]Process completed with exit code 1.\n"
        )
        log2 = (
            "2026-12-16T02:00:00Z ==99887==ERROR: AddressSanitizer: heap-buffer-overflow on address 0x7f9a12345678\n"
            "2026-12-16T02:00:00Z ##[error]Process completed with exit code 1.\n"
        )
        body1 = report.body(
            "Nightly",
            j,
            {"html_url": "https://github.com/o/r/actions/runs/1", "run_attempt": 1, "event": "schedule", "head_sha": "sha1", "head_branch": "main"},
            [],
            None,
            report.error_context(log1),
        )
        api = FakeApi([j], [{"number": 30, "title": t, "body": body1}], {20: log2}, head_sha="sha2")
        actions = report.report(api, 2, 1, "Nightly", dry_run=False, out=io.StringIO())
        self.assertEqual([(kind, num) for kind, _, num, _ in actions], [("skip", 30)])
        self.assertEqual(api.comments, [])

    def test_closes_duplicate_open_issues_sharing_exact_title(self):
        j = job(11, "families (jpeg) / jpeg / JPEG: Oracle", "failure")
        t = "Nightly: families (jpeg) / jpeg / JPEG: Oracle failed"
        body1 = report.body(
            "Nightly",
            j,
            {"html_url": "https://github.com/o/r/actions/runs/1", "run_attempt": 1, "event": "schedule", "head_sha": "sha1", "head_branch": "main"},
            report.failing_tests(LOG),
            None,
        )
        issues = [
            {"number": 25, "title": t, "body": body1},
            {"number": 12, "title": t, "body": body1},
        ]
        api = FakeApi([j], issues, {11: LOG}, head_sha="sha2")
        actions = report.report(api, 2, 1, "Nightly", dry_run=False, out=io.StringIO())
        self.assertEqual(
            [(kind, num) for kind, _, num, _ in actions],
            [("skip", 12), ("close_duplicate", 25)],
        )
        self.assertEqual(api.closed, [(25, "not planned", "Duplicate of #12; tracking this failure there.\n")])

    def test_dry_run_does_not_close_or_comment(self):
        jobs = [job(1, "families (jxl) / jxl / JXL: Tests", "success")]
        issues = [{"number": 50, "title": "Nightly: families (jxl) / jxl / JXL: Tests failed", "body": ""}]
        api = FakeApi(jobs, issues)
        out = io.StringIO()
        actions = report.report(api, 5, 1, "Nightly", dry_run=True, out=out)
        self.assertEqual([(kind, num) for kind, _, num, _ in actions], [("close", 50)])
        self.assertEqual(api.closed, [])
        self.assertIn("Would close #50", out.getvalue())

    def test_suppressed_failed_aggregator_blocks_auto_close_by_passing_sibling(self):
        jobs = [
            job(1, "deep / families (jxl) / jxl / JXL: Tests", "failure"),
            job(2, "deep / gate", "failure"),
            job(3, "gate", "success"),
        ]
        issues = [{"number": 70, "title": "Deep: gate failed", "body": ""}]
        api = FakeApi(jobs, issues, {1: LOG})
        actions = report.report(api, 10, 1, "Deep", dry_run=False, out=io.StringIO(), strip="deep / ")
        self.assertEqual(api.closed, [])
        self.assertEqual([(kind, num) for kind, _, num, _ in actions], [("create", None)])

    def test_failed_jobs_sharing_normalized_title_open_single_combined_issue(self):
        jobs = [
            job(1, "deep / gate", "failure"),
            job(2, "gate", "failure"),
        ]
        logs = {
            1: "2026-12-16T02:00:00Z test a::first ... FAILED\n",
            2: "2026-12-16T02:00:00Z test b::second ... FAILED\n",
        }
        api = FakeApi(jobs, [], logs)
        actions = report.report(api, 11, 1, "Deep", dry_run=False, out=io.StringIO(), strip="deep / ")
        self.assertEqual([(kind, title, tests) for kind, title, _, tests in actions], [
            ("create", "Deep: gate failed", ["a::first", "b::second"]),
        ])
        self.assertEqual(len(api.created), 1)
        self.assertIn("**deep / gate**", api.created[0][1])
        self.assertIn("**gate**", api.created[0][1])
        self.assertIn("- `a::first`", api.created[0][1])
        self.assertIn("- `b::second`", api.created[0][1])

    def test_failure_signature_ignores_failing_test_order(self):
        sig1 = report.failure_signature("failure", ["a::one", "b::two"], None)
        sig2 = report.failure_signature("failure", ["b::two", "a::one"], None)
        self.assertEqual(sig1, sig2)

    def test_combined_signature_distinguishes_swapped_job_failures(self):
        fail_sig = report.failure_signature("failure", [], "exit 1")
        cancel_sig = report.failure_signature("cancelled", [], "exit 1")
        sig_a = report.combined_signature([("deep / gate", fail_sig), ("gate", cancel_sig)])
        sig_b = report.combined_signature([("deep / gate", cancel_sig), ("gate", fail_sig)])
        self.assertNotEqual(sig_a, sig_b)
        self.assertEqual(report.combined_signature([("gate", fail_sig)]), fail_sig)


if __name__ == "__main__":
    unittest.main()

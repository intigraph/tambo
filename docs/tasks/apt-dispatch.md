# Verify APT publication

Set the Actions secret `APT_DISPATCH_TOKEN` in the Tambo repository to a
fine-grained token with Contents write access to `scbrown/apt` only.

After a release PR or a direct tag push, check that the GitHub release has
its archives and that **Notify scbrown/apt** succeeded without a warning. In
[APT Actions](https://github.com/scbrown/apt/actions), confirm a publish run
with event `repository_dispatch` immediately after the release and verify
the Tambo package version. A successful dispatch only confirms acceptance.

Without the secret, the job warns, skips the dispatch and succeeds. The next
scheduled APT run then picks up the release. With the secret set, a rejected
or failed dispatch still fails the job.

If notification fails, check the secret, its expiry and repository access.
Check for an existing APT run before retrying a timed-out request. Re-run
only the failed notification job after fixing the problem. The GitHub
release is already public.

Run `python3 scripts/test-apt-dispatch.py` to check the workflow offline.

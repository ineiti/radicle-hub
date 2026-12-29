# syntax=docker/dockerfile:1
# v1: plain docker:dind sandbox (gVisor from v2 — see spec/ci/ci-security.md).
FROM docker:29-dind
# v2: entrypoint refuses to start dockerd unless the kernel is gVisor (runsc),
#     then sets up forwarding + SNAT and drops job bridges -> :2375-2376.

# The CI stand-in for the local bench image: a plain-scripts Python project (no packaging file)
# committed at /app, with git, curl and Python. No Claude Code and no Forge: run.sh installs
# both, as it does on the bench image.
# Pinned so two runs of one commit test the same image: the base image by digest, and the packages by version from
# Debian's snapshot archive at a fixed date (the live mirror drops superseded versions). Move the date, the digest
# and the versions together.
FROM python:3.13-slim-bookworm@sha256:f0fa218d5b06f9b9235024fa061cde2cb141f726de52134471053d2d9b5324a3
ARG SNAPSHOT=20261201T000000Z
RUN sed -i -e "s|^URIs: http://deb.debian.org/debian-security|URIs: http://snapshot.debian.org/archive/debian-security/$SNAPSHOT|" \
        -e "s|^URIs: http://deb.debian.org/debian\$|URIs: http://snapshot.debian.org/archive/debian/$SNAPSHOT|" \
        /etc/apt/sources.list.d/debian.sources \
    && apt-get -o Acquire::Check-Valid-Until=false update \
    && apt-get install -y --no-install-recommends \
        ca-certificates=20250419~deb12u2 curl=7.88.1-10+deb12u15 git=1:2.39.5-0+deb12u3 \
    && rm -rf /var/lib/apt/lists/*
COPY fixture/ /app/
WORKDIR /app
RUN git init -q -b main \
    && git add -A \
    && git -c user.name=fixture -c user.email=fixture@example.invalid commit -qm "fixture baseline"

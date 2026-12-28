# A Linux desktop nobody sees, for trying SkyShot on whole tasks. See run.py.
FROM rust:1-bookworm
RUN apt-get update && apt-get install -y --no-install-recommends libasound2-dev libssl-dev pkg-config \
    xvfb xauth xfwm4 dbus-x11 at-spi2-core chromium mousepad galculator fonts-dejavu imagemagick python3 && rm -rf /var/lib/apt/lists/*
ENV CARGO_HOME=/build/cargo CARGO_TARGET_DIR=/build/target GTK_MODULES=gail:atk-bridge NO_AT_BRIDGE=0
WORKDIR /src

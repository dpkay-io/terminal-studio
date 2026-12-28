# Where scripts/check.sh runs the Linux checks: the Ubuntu of GitHub's
# ubuntu-latest, with what .github/workflows/ci.yml installs there. Tests run
# as an ordinary user, as on GitHub: root may write where a test expects it
# can't.
FROM ubuntu:26.04
ENV DEBIAN_FRONTEND=noninteractive
# git from where GitHub's image has it: some scenarios show what git says.
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends ca-certificates software-properties-common \
 && add-apt-repository -y ppa:git-core/ppa \
 && apt-get install -y -qq --no-install-recommends \
      build-essential curl git locales rsync \
      pkg-config libxkbcommon-dev libwayland-dev libx11-dev libxcb1-dev \
      gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 \
 && locale-gen C.UTF-8 && rm -rf /var/lib/apt/lists/*
ENV LANG=C.UTF-8
RUN useradd --create-home --shell /bin/bash runner \
 && install -d -o runner /work /work/src /work/target
USER runner
ENV PATH=/home/runner/.cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
COPY rust-toolchain.toml /tmp/toolchain/
RUN cd /tmp/toolchain && rustup toolchain install && rustup target add x86_64-pc-windows-gnu \
 && install -d /home/runner/.cargo/registry
ENV CARGO_TARGET_DIR=/work/target CHECK_IN_CONTAINER=1
WORKDIR /work/src

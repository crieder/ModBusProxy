# Mehrstufig: statisches musl-Binary mit C-Toolchain (ring) bauen, dann in ein leeres Image.
FROM rust:1-alpine AS bau
LABEL mbp-bau=1
RUN apk add --no-cache musl-dev gcc
WORKDIR /src
COPY . .
# im Container ist der Host selbst musl: gcc linkt, rust-lld aus .cargo/config.toml gilt nur für Windows
ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=gcc
RUN cargo build --release --locked -p mbp-server --target x86_64-unknown-linux-musl

FROM scratch
COPY --from=bau /src/target/x86_64-unknown-linux-musl/release/mbp /mbp
# Lizenz- und Hinweistexte gehören in jedes ausgelieferte Image
COPY --from=bau /src/LICENSE /src/NOTICE /src/LOGO-LICENSE.txt /src/THIRD-PARTY-NOTICES /usr/share/doc/mbp/
USER 1038:100
ENV TZ=Europe/Vienna MBP_CONFIG=/config/mbp.json
ENTRYPOINT ["/mbp"]

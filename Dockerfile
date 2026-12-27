# syntax=docker/dockerfile:1.7
FROM rust:1.98-trixie AS build
ARG SERVICE
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin "${SERVICE}" \
    && mkdir /out \
    && cp "target/release/${SERVICE}" /out/service

FROM gcr.io/distroless/cc-debian13:nonroot
COPY --from=build /out/service /usr/local/bin/service
STOPSIGNAL SIGINT
ENTRYPOINT ["/usr/local/bin/service"]

# The relay's image: one static program, and the certificates it checks
# Apple's with. Built from the repository's root -- `deploy.sh` does it:
#
#   docker build -f crates/jatayu-relay/deploy/Dockerfile -t jatayu-relay .
FROM rust:1.99-alpine AS build
RUN apk add --no-cache build-base
WORKDIR /src
COPY . .
RUN cargo build --release --locked -p jatayu-relay \
    && cp target/release/jatayu-relay /jatayu-relay

FROM gcr.io/distroless/static-debian12:nonroot
COPY --from=build /jatayu-relay /jatayu-relay
EXPOSE 8080
ENTRYPOINT ["/jatayu-relay"]

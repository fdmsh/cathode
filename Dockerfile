# Build: docker build -t cathode .
# Run:   docker compose up -d   (login and password are in `docker logs cathode`)
ARG RUST_IMAGE=rust:1-alpine
FROM ${RUST_IMAGE} AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock* ./
COPY src ./src
COPY web ./web
RUN cargo build --release

FROM alpine:3
ARG XRAY_VERSION=v26.11.9
RUN apk add --no-cache ca-certificates \
 && apk add --no-cache --virtual .dl curl unzip \
 && case "$(uname -m)" in x86_64) f=Xray-linux-64.zip ;; aarch64) f=Xray-linux-arm64-v8a.zip ;; *) echo "arch?"; exit 1 ;; esac \
 && curl -fsSL -o /tmp/x.zip "https://github.com/XTLS/Xray-core/releases/download/${XRAY_VERSION}/${f}" \
 && mkdir -p /opt/cathode/xray && unzip -q /tmp/x.zip xray geoip.dat geosite.dat -d /opt/cathode/xray \
 && rm /tmp/x.zip && apk del .dl
COPY --from=build /src/target/release/cathode /opt/cathode/cathode
ENV CATHODE_DATA=/data
VOLUME /data
ENTRYPOINT ["/opt/cathode/cathode"]
CMD ["run", "--xray", "/opt/cathode/xray/xray"]

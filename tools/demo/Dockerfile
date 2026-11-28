FROM node:24-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential curl git libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev pkg-config patchelf \
    && rm -rf /var/lib/apt/lists/*
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
ENV PATH=/root/.cargo/bin:$PATH
WORKDIR /src
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
RUN npm run tauri build -- --debug --no-bundle

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends \
    libwebkit2gtk-4.1-0 libayatana-appindicator3-1 librsvg2-2 libssl3 \
    xvfb xauth x11-utils x11-apps x11-xserver-utils openbox dbus-x11 xdotool ffmpeg \
    fonts-dejavu-core fonts-noto-cjk tesseract-ocr tesseract-ocr-eng tesseract-ocr-jpn \
    && rm -rf /var/lib/apt/lists/* /usr/share/applications /usr/local/share/applications \
    && useradd -m demo && mkdir /result && chown demo:demo /result
COPY --from=build /src/src-tauri/target/debug/shun /usr/local/bin/shun
COPY tools/demo/capture.sh /usr/local/bin/capture-demo
COPY tools/demo/fixtures /usr/local/share/shun-demo
USER demo
ENV LANG=C.UTF-8 WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1

ENTRYPOINT ["dbus-run-session", "--", "timeout", "180", "bash", "/usr/local/bin/capture-demo"]

FROM node:26-alpine AS builder

# Mirror the sibling checkout layout (kob/kobload/web and kob/koblibs) so the
# "file:../../koblibs" path in package.json resolves for npm. `npm install`
# (rather than `npm ci`) is used because platform-specific optional deps
# (lightningcss, etc.) aren't fully resolved in the lockfile.
COPY --from=koblibs . /src/koblibs
WORKDIR /src/mono/web
COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm install
COPY . .
RUN npm run build

FROM nginx:1.31.11-alpine AS prod
LABEL org.opencontainers.image.source="https://github.com/Kobbler-Media/kobload"
COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=builder /src/mono/web/build /usr/share/nginx/html
EXPOSE 80

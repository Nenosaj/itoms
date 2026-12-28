#!/usr/bin/env bash
set -euo pipefail
case "$1" in
  itoms)
    files=$(mktemp -d)
    container=$(docker run -d --network none --read-only --cap-drop ALL \
      --security-opt no-new-privileges \
      -e ITOMS_ENV=development -e ITOMS_DB_PORT=1 \
      -e ITOMS_RUNTIME_PASSWORD=ci-fixture -e "ITOMS_AUTH_KEY=$(printf '%064d' 1)" \
      tmg-candidate:ci)
    trap 'docker rm -f -v "$container" >/dev/null; rm -rf -- "$files"' EXIT
    docker cp "$container:/opt/itoms/web/index.html" "$files/index.html"
    docker cp "$container:/opt/itoms/migrations" "$files/migrations"
    test -s "$files/index.html"
    test -n "$(find "$files/migrations" -name '*.sql' -print -quit)"
    docker run --rm --network "container:$container" \
      node:24-trixie-slim@sha256:dba4ec110a0d6a2f5c030319586a231e634325e344b80577e25f9cbf303aa6f7 \
      node --input-type=module -e '
        import assert from "node:assert/strict";
        import { setTimeout } from "node:timers/promises";
        for (let attempt = 0; ; attempt++) {
          try {
            const health = await fetch("http://127.0.0.1:38180/api/health", {signal: AbortSignal.timeout(1000)});
            assert.equal(health.status, 200);
            assert.equal((await health.json()).status, "ok");
            break;
          } catch (error) {
            if (attempt === 29) throw error;
            await setTimeout(1000);
          }
        }
        const ready = await fetch("http://127.0.0.1:38180/api/ready", {signal: AbortSignal.timeout(5000)});
        assert.equal(ready.status, 503);
      '
    exit 0
    ;;
  snipe-it)
    docker run --rm --network none --entrypoint /bin/sh tmg-candidate:ci \
      -ec 'test "$(readlink /var/www/html/public/uploads)" = /var/lib/snipeit/data/uploads; test -f /var/www/html/vendor/autoload.php'
    exit
    ;;
  network-monitor) port=4070; endpoint=/health ;;
  bandwidth-report-live) port=3000; endpoint=/ ;;
  zk-attendance) port=5050; endpoint=/api/devices ;;
  *) exit 2 ;;
esac
container=$(docker run -d --publish "127.0.0.1::$port" tmg-candidate:ci)
trap 'docker rm -f -v "$container" >/dev/null' EXIT
address=$(docker port "$container" "$port/tcp")
for attempt in {1..30}; do
  if curl --silent --fail --max-time 2 "http://$address$endpoint" >/dev/null; then exit 0; fi
  sleep 1
done
echo 'Isolated image smoke check failed.' >&2
exit 1

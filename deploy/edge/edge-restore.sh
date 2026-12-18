#!/usr/bin/env bash
# Keeps the crm.abuzhuma.com vhost present in the shared neo-edge nginx (docs/016).
# Same keeper as abuzhuma.com has on this host (abuzhuma repo, deploy/edge).
#
# /app/edge is replaced wholesale by the NEO deploy (rsync --delete from /app/edge.next),
# which drops any file not in the NEO repo. This script puts our vhost back and reloads
# nginx. It is triggered by crm-edge.path (on changes to /app/edge/conf.d) and by
# crm-edge.timer (every 2 min, belt and braces). Idempotent; safe to run by hand.
#
# It also takes care of the certificate: a short-lived self-signed placeholder keeps the
# nginx config valid until DNS points here, then a real Let's Encrypt cert is issued via
# the webroot the edge already serves for every host (01-default.conf + acme snippet).
#
# The edge is shared with other projects, so this script never puts a file into its conf.d
# that nginx has not accepted first (see validate_with_ours), and never removes or edits
# anything but its own vhost.
set -euo pipefail

DOMAIN=crm.abuzhuma.com
SRC=/app/crm/edge/$DOMAIN.conf
DST=/app/edge/conf.d/$DOMAIN.conf
LE=/etc/letsencrypt
WEBROOT=/var/www/certbot
ACME_EMAIL="${ACME_EMAIL:-admin@neo.pw}"
STAMP=/app/crm/.cert-attempt

log() { echo "crm-edge: $*"; }

# One run at a time: the deploy, the path unit and the timer can start it together, and two
# runs writing the placeholder at once leave a key and a certificate that do not match.
exec 9>/app/crm/.edge.lock
flock 9

edge_running() { docker ps --format '{{.Names}}' | grep -qx neo-edge; }
edge_image() { docker inspect -f '{{.Config.Image}}' neo-edge 2>/dev/null || echo nginx:stable; }

# nginx -t of the live edge config with our vhost added, run in a throwaway container with
# the edge's mounts, so a vhost nginx would refuse never lands in the shared conf.d.
# The output is left in $out.
validate_with_ours() {
  local tmp rc=0
  tmp=$(mktemp -d)
  cp -a /app/edge/conf.d "$tmp/conf.d"
  install -m 644 "$SRC" "$tmp/conf.d/$DOMAIN.conf"
  out=$(docker run --rm --pull never \
      -v "$tmp/conf.d:/etc/nginx/conf.d:ro" \
      -v /app/edge/snippets:/etc/nginx/snippets:ro \
      -v "$LE:$LE:ro" -v "$WEBROOT:$WEBROOT:ro" \
      "$(edge_image)" nginx -t 2>&1) || rc=$?
  rm -rf "$tmp"
  return "$rc"
}

# HTTP code the edge answers for our domain; 000 when it rejects the TLS handshake, which is
# what the default server does for names it has no vhost for
served_code() {
  curl -ksS -o /dev/null -w '%{http_code}' --max-time 10 \
    --resolve "$DOMAIN:443:127.0.0.1" "https://$DOMAIN/" 2>/dev/null || true
}
has_real_cert() { [ -f "$LE/live/$DOMAIN/fullchain.pem" ] && [ ! -f "$LE/live/$DOMAIN/.placeholder" ]; }

# Made aside and moved in whole, so nginx never sees a key from one pair and a certificate
# from another.
make_placeholder() {
  local tmp
  tmp=$(mktemp -d "$LE/live/.$DOMAIN.XXXXXX")
  openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 7 \
    -subj "/CN=$DOMAIN" -keyout "$tmp/privkey.pem" -out "$tmp/fullchain.pem" 2>/dev/null
  touch "$tmp/.placeholder"
  chmod 755 "$tmp"
  rm -rf "$LE/live/$DOMAIN"
  mv "$tmp" "$LE/live/$DOMAIN"
  log "placeholder certificate for $DOMAIN"
}

# A placeholder whose key and certificate do not match (left by an older version of this
# script) is made again.
placeholder_broken() {
  [ -f "$LE/live/$DOMAIN/.placeholder" ] || return 1
  [ "$(openssl pkey -in "$LE/live/$DOMAIN/privkey.pem" -pubout 2>/dev/null)" != "$(openssl x509 -in "$LE/live/$DOMAIN/fullchain.pem" -noout -pubkey 2>/dev/null)" ]
}

my_ip() { curl -fsS --max-time 5 https://api.ipify.org 2>/dev/null || hostname -I | awk '{print $1}'; }

# true when $1 has an A record pointing at this host
dns_points_here() {
  local got
  got=$(getent ahostsv4 "$1" 2>/dev/null | awk '{print $1}' | head -1)
  [ -n "$got" ] && [ "$got" = "$(my_ip)" ]
}

rate_limited() {
  # at most one certbot attempt per hour
  if [ -f "$STAMP" ] && [ "$(( $(date +%s) - $(stat -c %Y "$STAMP") ))" -lt 3600 ]; then return 0; fi
  touch "$STAMP"
  return 1
}

# The service has one name, no www.
try_issue() {
  # DNS first: the check is local and cheap, and the hourly limit is for certbot only,
  # so the certificate follows within minutes of the A record being changed.
  dns_points_here "$DOMAIN" || { log "DNS for $DOMAIN does not point here yet; keeping placeholder"; return 1; }
  rate_limited && return 1
  rm -rf "$LE/live/$DOMAIN"
  if certbot certonly --webroot -w "$WEBROOT" -d "$DOMAIN" \
       --non-interactive --agree-tos -m "$ACME_EMAIL" --key-type ecdsa --quiet; then
    log "issued Let's Encrypt certificate for $DOMAIN"
    return 0
  fi
  log "certbot failed; back to placeholder"
  make_placeholder
  return 1
}

changed=0
mkdir -p "$WEBROOT"

# 1. certificate
if ! has_real_cert; then
  if [ ! -f "$LE/live/$DOMAIN/.placeholder" ] || placeholder_broken; then make_placeholder; fi
  if edge_running && [ -f "$DST" ] && try_issue; then changed=1; fi
fi

# 2. vhost file: checked against the live edge config before it goes in
if ! cmp -s "$SRC" "$DST"; then
  if ! validate_with_ours; then
    log "nginx -t fails with $SRC added to the edge config; NOT installing it. Output:"
    echo "$out"
    exit 1
  fi
  install -m 644 "$SRC" "$DST"
  log "installed $DST"
  changed=1
fi

# 3. the file can be in place while the running nginx was loaded without it: a NEO deploy
#    reloading in between, a reload that failed while the edge was being recreated
if [ "$changed" = 0 ] && [ -f "$DST" ] && edge_running && [ "$(served_code)" = 000 ]; then
  log "the edge does not serve $DOMAIN; reloading"
  changed=1
fi

# 4. reload only if something changed and the live config is valid
if [ "$changed" = 1 ] && edge_running; then
  if out=$(docker exec neo-edge nginx -t 2>&1); then
    docker exec neo-edge nginx -s reload
    log "nginx reloaded"
  else
    # Never leave a file that stops the shared edge from starting. If nginx names our
    # vhost or certificate, take the vhost out; step 2 puts it back once nginx accepts it.
    # Otherwise (the edge is being recreated, another vhost) change nothing: the next run
    # sees the site is not served and reloads.
    if grep -qF -e "conf.d/$DOMAIN.conf" -e "live/$DOMAIN/" <<<"$out"; then
      rm -f "$DST"
      log "removed $DST: nginx -t fails because of it"
    fi
    log "nginx -t failed inside neo-edge; NOT reloading. Output:"
    echo "$out"
    exit 1
  fi
fi

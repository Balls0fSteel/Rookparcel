#!/bin/sh
# Installed on the FreeBSD server as /usr/local/sbin/hcloud-deadline and run from /etc/crontab every
# 5 minutes. Once the epoch in /root/.hcloud-deadline (mode 600: TOKEN, ID, AT) has passed, it asks
# the Hetzner Cloud API to delete this server. Base system only (fetch cannot send DELETE, and curl
# may not be installed yet), so the request goes through openssl s_client with certificate checks.
#
#   hcloud-deadline         delete the server if the deadline has passed
#   hcloud-deadline check   GET this server instead (proves token, id and TLS); prints the status line
. /root/.hcloud-deadline
if [ "${1:-}" = check ]; then
    method=GET
else
    [ "$(date +%s)" -ge "$AT" ] || exit 0
    method=DELETE
    echo "$(date -u '+%Y-%m-%d %H:%M:%S') deadline $AT passed, deleting server $ID"
fi
if [ -e /etc/ssl/cert.pem ]; then ca="-CAfile /etc/ssl/cert.pem"; else ca="-CApath /etc/ssl/certs"; fi
printf '%s /v1/servers/%s HTTP/1.1\r\nHost: api.hetzner.cloud\r\nAuthorization: Bearer %s\r\nUser-Agent: hcloud-deadline\r\nConnection: close\r\n\r\n' \
    "$method" "$ID" "$TOKEN" |
    openssl s_client -quiet -verify_return_error -verify_hostname api.hetzner.cloud $ca \
        -connect api.hetzner.cloud:443 -servername api.hetzner.cloud 2>/dev/null | head -1

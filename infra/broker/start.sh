#!/bin/sh
# Puts the secrets into the config, then starts the broker. Refuses to start without them.
set -eu

for name in BROKER_TOKEN_SECRET BROKER_API_TOKEN; do
	eval "value=\${$name:-}"
	if [ "${#value}" -lt 32 ] || ! printf %s "$value" | grep -Eq '^[A-Za-z0-9_-]+$'; then
		echo "$name needs at least 32 letters, digits, dashes or underscores" >&2
		exit 1
	fi
	sed -i "s/@$name@/$value/" rmqtt-plugins/*.toml
done

exec ./rmqtt-bin/rmqttd

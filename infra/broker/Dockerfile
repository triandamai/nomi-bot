# RMQTT with everything closed that the apps don't need. Build from this folder.
FROM rmqtt/rmqtt:0.24.0@sha256:9d9496cfbe4c853d1246a4a151bab652898130b0a819ff69fbae9a786865a637
# The keys that come with the image are public.
RUN rm -f rmqtt-bin/rmqtt.key rmqtt-bin/rmqtt.pem && rm -rf rmqtt-plugins && mkdir -p /var/log/rmqtt
COPY rmqtt.toml start.sh ./
COPY plugins rmqtt-plugins
EXPOSE 1883 8080 6060
ENTRYPOINT ["sh", "start.sh"]

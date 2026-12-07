FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends msitools python3 && rm -rf /var/lib/apt/lists/*
COPY installer/check_msi.py /usr/local/bin/check_msi.py
ENTRYPOINT ["python3", "/usr/local/bin/check_msi.py"]

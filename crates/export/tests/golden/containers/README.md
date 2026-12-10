# Running this site in containers

These files run each service of the site in its own container, with the Open Container Initiative's image format and the Compose
specification. They work with Docker and with Podman.

## What to do

1. Put the site file in this folder, named `site.webcraft`. The image is built with it.
2. Copy `.env.example` to `.env`, and fill in every line. Make the key with `openssl rand -base64 48`. Keep `.env` private.
3. Start it: `docker compose up --build`, or `podman compose up --build`.
4. Put a TLS proxy in front of `127.0.0.1:8080`, the one port that is published, and let the proxy answer on your site's address.
5. Back up the volumes. Each service keeps its data in a volume named after it, `<service>-data`.

## Pin what you build from

The `Containerfile` installs WebCraft at one commit (`WEBCRAFT_REV`). If it says `main`, give a commit with
`--build-arg WEBCRAFT_REV=<commit>`, so a later build is the same as this one. Do the same for the images it starts from: pin each to a
digest.

## What this does not do

- **No TLS.** The services talk to each other over plain http on the Compose network. Every message is signed and has a time, but
  anyone who can read that network can read them. Keep it private, and run the services on one machine or over a network you trust.
- **No orchestrator files.** Nothing for Kubernetes or any other orchestrator is written. They can read the image and these documents.
- **No pictures or fonts.** Files the site names, like pictures, are not copied into the image. Add a `COPY` line for them to the
  `Containerfile` if the site uses any.

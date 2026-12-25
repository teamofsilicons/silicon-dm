# Deploying DM

Last updated: 2026-12-26

## What this is

Everything that puts the DM service on a server. The website is not here: it runs on Vercel, and [the deployment page](../docs/operations/deployment.md) has its steps. That page is the runbook. This one says what each file is for.

| Path | What it is | Used today |
| --- | --- | --- |
| [`native/`](native) | Runs `dm-api` and `dm-worker` on the host itself, as systemd services. `Dockerfile` only builds the programs, and `release.py` installs a release or goes back. | Yes, in production |
| [`runtime-grants.sql`](runtime-grants.sql) | What the service's database role may do. Applied after every migration. | Yes |
| `ting-*.schema.json` | The two kinds of update DM registers at Silicon Ting | Yes |
| [`aws/`](aws/README.md) | CloudFormation templates: one host, [Fargate](aws/README.fargate.md) and [a gateway](aws/README.gateway.md) | No, the alternative |
| [`parallel/`](parallel) | The scripts for the container setup before `native/` | No, kept for going back |
| [`verification/`](verification) | What was checked after earlier releases | Records only |

## How a release goes

1. The workflow `deployment-images.yml` builds the programs and packs them with `release.py` and checksums.
2. A Carbon backs up the database and copies the pack to the host.
3. `release.py install` checks the pack while DM still runs. Then it stops both services, runs `dm-migrate`, applies the grants and starts the new release.
4. It waits until the service answers. If anything fails, the release before it runs again.

Releasing is a deliberate step a Carbon takes. Nothing here runs by itself after a merge.

## Test it

```sh
python3 -m unittest discover -s deploy/native -p 'test_*.py'
python3 -m unittest discover -s deploy/aws -p 'test_*.py'
```

The tests change nothing outside their own temporary folders.

## Settings and addresses

The settings are in files on the host that only root reads, one `KEY=value` a line. [The configuration page](../docs/reference/configuration.md) lists them. `release.py` writes them again for systemd at every install, so change the first files and install the same release again.

## Where data is kept

In PostgreSQL outside the host. A host can be replaced without losing messages.

## Things that surprise people

- Going back does not undo migrations. That works because migrations only add.
- A new table that is not in `runtime-grants.sql` works in tests and fails in production.
- `aws/production.yaml` contains a copy of `aws/bootstrap.sh`. Change the script, then run `python3 deploy/aws/render.py`.

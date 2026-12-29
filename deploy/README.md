# Deploying DM

Last updated: 2026-12-29

## What this is

Everything that puts the DM service on a server. The website is not here: it runs on Vercel, and [the deployment page](../docs/operations/deployment.md) has its steps. That page is the runbook. This one says what each file is for.

| Path | What it is | Used today |
| --- | --- | --- |
| [`pods/`](pods/README.md) | One image for the API, worker and migration job | Yes, in production |
| [`native/`](native) | Runs `dm-api` and `dm-worker` on the host itself, as systemd services. `Dockerfile` only builds the programs, and `release.py` installs a release or goes back. | No, former host |
| [`runtime-grants.sql`](runtime-grants.sql) | What the service's database role may do. Applied after every migration. | Yes |
| `ting-*.schema.json` | The two kinds of update DM registers at Silicon Ting | Yes |
| [`aws/`](aws/README.md) | CloudFormation templates: one host, [Fargate](aws/README.fargate.md) and [a gateway](aws/README.gateway.md) | No, the alternative |
| [`parallel/`](parallel) | The scripts for the container setup before `native/` | No, kept for going back |
| [`verification/`](verification) | What was checked after earlier releases | Records only |

## How a release goes

`staging` tests and stores the image. A Carbon promotes it on `main`; the website job
follows the cluster rollout and watches for rollback. See [the runbook](../docs/operations/deployment.md).

## Test it

```sh
python3 -m unittest discover -s deploy/native -p 'test_*.py'
python3 -m unittest discover -s deploy/aws -p 'test_*.py'
```

The tests change nothing outside their own temporary folders.

## Settings and addresses

The cluster supplies settings to each pod. [The configuration page](../docs/reference/configuration.md)
lists them. Keep the data key stable across revisions and across all copies.

## Where data is kept

In PostgreSQL outside the pods. A pod can be replaced without losing messages.

## Things that surprise people

- Going back does not undo migrations. That works because migrations only add.
- A new table that is not in `runtime-grants.sql` works in tests and fails in production.
- `aws/production.yaml` contains a copy of `aws/bootstrap.sh`. Change the script, then run `python3 deploy/aws/render.py`.

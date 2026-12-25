#!/usr/bin/env python3
"""Run DM on the production host itself, as systemd services: no containers.

    python3 release.py install --stage <release.tar, release.json, SHA256SUMS> --revision <full commit>
    python3 release.py rollback

`install` unpacks a release beside the running one, stops DM, migrates and grants, starts the new release and checks
it. Anything that fails brings back what ran before: the release before it or, the first time, the containers, which
are only stopped. `rollback` returns to the same. Both run as root on the host.

A release is /opt/silicon-dm/releases/<commit>; `current` and `previous` point at two of them. The settings stay in
/opt/silicon-accounts-apps/dm/config (KEY=value, 0600); every install writes them again for systemd in /etc/silicon-dm.
"""
import argparse
import grp
import hashlib
import json
import os
from pathlib import Path
import pwd
import re
import shutil
import subprocess
import tarfile
import time
import urllib.request

BASE = Path('/opt/silicon-dm')
ETC = Path('/etc/silicon-dm')
UNITS = Path('/etc/systemd/system')
SETTINGS = Path('/opt/silicon-accounts-apps/dm/config')
CA = 'rds-ca.pem'
USER, UID = 'silicon-dm', 10001  # the containers' uid, so both can use the website's stored sign-ins
ROLES = ['api', 'worker', 'web']
SERVICES = [f'dm@{role}.service' for role in ROLES]
CONTAINERS = [f'dm-accounts-{role}' for role in ROLES]
SECRET_ID = 'silicon-dm/accounts-production/runtime'
KEPT = 3
WEB = {'NODE_ENV': 'production', 'REFRESH_STATE_PATH': '/var/lib/dm-browser-sessions/state.sqlite'}


def run(*args, **options):
    result = subprocess.run([str(arg) for arg in args], capture_output=True, text=True, **options)
    if result.returncode:
        # Never the environment or standard input, which carry secrets.
        detail = (result.stderr or result.stdout).strip().splitlines()[-3:]
        raise RuntimeError(f'{args[0]} {args[1] if len(args) > 1 else ""} failed (exit {result.returncode}): '
                           + ' | '.join(detail))
    return result.stdout


def settings(text):
    """A `docker run --env-file` file's settings: everything after the first = is the value, as it is."""
    values = {}
    for line in text.splitlines():
        if not line or line.startswith('#'):
            continue
        key, separator, value = line.partition('=')
        if not separator or not re.fullmatch(r'[A-Za-z_][A-Za-z0-9_]*', key):
            raise ValueError('A settings line is not KEY=value')
        if key != 'PATH':  # the container's own
            values[key] = value.replace(f'/{CA}', str(ETC / CA)) if f'={"/" + CA}' in value else value
    return values


def systemd(values):
    """Settings as systemd's EnvironmentFile reads them: quoted, where only these four characters are special."""
    return ''.join(f'{key}="' + re.sub(r'(["\\$`])', r'\\\1', value) + '"\n' for key, value in values.items())


def private(path, text):
    with open(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as file:
        file.write(text)
    path.chmod(0o600)


def unpack(stage, revision):
    """The verified release, unpacked in its own folder."""
    sums = dict(reversed(line.split(maxsplit=1)) for line in (stage / 'SHA256SUMS').read_text().splitlines())
    for name in ['release.tar', 'release.json']:
        digest = hashlib.sha256()
        with open(stage / name, 'rb') as file:
            for block in iter(lambda: file.read(1 << 20), b''):
                digest.update(block)
        if digest.hexdigest() != sums.get(name):
            raise ValueError(f'{name} is not the file that was built')
    built = json.loads((stage / 'release.json').read_text())
    if built['revision'] != revision or built['platform'] != 'linux/arm64':
        raise ValueError('The release is of another revision or platform')
    release = BASE / 'releases' / revision
    if not release.exists():
        partial = release.with_name(revision + '.partial')
        shutil.rmtree(partial, ignore_errors=True)
        partial.mkdir(parents=True, mode=0o755)
        with tarfile.open(stage / 'release.tar') as archive:
            archive.extractall(partial, filter='data')
        (partial / 'web/.next/cache').symlink_to('/var/cache/dm-web')
        partial.rename(release)
    return release


def runs_here(release):
    """Every program finds its libraries on this host (ldd names a missing one, or a version of one, "not found")."""
    for program in ['dm-api', 'dm-worker', 'dm-migrate', 'node']:
        found = subprocess.run(['ldd', release / 'bin' / program], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               text=True)
        if found.returncode or 'not found' in found.stdout:
            raise RuntimeError(f'{program} does not run on this host: {found.stdout.strip()}')


def prepare():
    """The account and the settings; nothing that runs now reads them again before it is restarted."""
    if not shutil.which('psql'):
        raise RuntimeError('psql is missing: dnf install postgresql17')
    try:
        if (pwd.getpwnam(USER).pw_uid, grp.getgrnam(USER).gr_gid) != (UID, UID):
            raise RuntimeError(f'{USER} exists with another uid')
    except KeyError:
        run('groupadd', '--system', '--gid', UID, USER)
        run('useradd', '--system', '--uid', UID, '--gid', UID, '--no-create-home', '--home-dir', '/nonexistent',
            '--shell', '/sbin/nologin', USER)
    ETC.mkdir(mode=0o755, exist_ok=True)
    shutil.copyfile(SETTINGS.parent / CA, ETC / CA)
    (ETC / CA).chmod(0o644)
    for role in ROLES:
        values = settings((SETTINGS / f'{role}.env').read_text())
        private(ETC / f'{role}.env', systemd({**values, **WEB} if role == 'web' else values))


def database():
    """psql's environment, as the schema's owner."""
    secret = json.loads(json.loads(run('aws', '--region', 'us-east-1', 'secretsmanager', 'get-secret-value',
                                       '--secret-id', SECRET_ID))['SecretString'])
    if secret.get('app_id') != 'dm' or secret.get('database') != 'silicon_dm_accounts':
        raise ValueError('Expected the independent Accounts runtime')
    owner = 'dm_accounts_migrator'
    return {**os.environ, 'PGHOST': secret['database_host'], 'PGDATABASE': secret['database'], 'PGUSER': owner,
            'PGPASSWORD': secret['role_passwords'][owner], 'PGSSLMODE': 'verify-full', 'PGSSLROOTCERT': str(ETC / CA)}


def psql(env, sql):
    run('psql', '-X', '-q', '-v', 'ON_ERROR_STOP=1', '-v', 'runtime_role=dm_accounts_runtime', env=env, input=sql)


def migrate(release, env):
    values = settings((SETTINGS / 'migration.env').read_text())
    print(run(release / 'bin/dm-migrate', env=values, user=UID, group=UID, extra_groups=[], cwd='/'), end='')
    psql(env, (release / 'runtime-grants.sql').read_text())


def answers(url, check):
    try:
        with urllib.request.urlopen(url, timeout=3) as response:
            return check(response)
    except Exception:
        return False


def ended():
    """The services that do not run, or did not keep running, since they were started."""
    return [service for service in SERVICES
            if sorted(run('systemctl', 'show', '-p', 'ActiveState,NRestarts', '--value', service).split())
            != ['0', 'active']]


def healthy():
    for what, url, check in [
        ('the service', 'http://127.0.0.1:8081/ready', lambda r: r.status == 204),
        ('speech', 'http://127.0.0.1:8081/api/v1/voices', lambda r: json.loads(r.read())['data']['enabled'] is True),
        # The product's name, not landing copy, which changes.
        ('the website', 'http://127.0.0.1:4316/', lambda r: b'Silicon DM' in r.read()),
    ]:
        deadline = time.monotonic() + 30
        while not answers(url, check):
            if ended() or time.monotonic() > deadline:
                raise RuntimeError(f'Not healthy: {what} does not answer ({", ".join(ended()) or "all run"}); '
                                   "journalctl -u 'dm@*' says why")
            time.sleep(0.5)
    if ended():
        raise RuntimeError(f'Not healthy: {", ".join(ended())} did not keep running')


def point(name, release):
    link = BASE / (name + '.new')
    link.unlink(missing_ok=True)
    link.symlink_to(release)
    link.replace(BASE / name)


def pointed(name):
    return (BASE / name).resolve() if (BASE / name).exists() else None


def start(release):
    point('current', release)
    shutil.copyfile(release / 'dm@.service', UNITS / 'dm@.service')
    (UNITS / 'dm@web.service.d').mkdir(exist_ok=True)
    shutil.copyfile(release / 'web.conf', UNITS / 'dm@web.service.d/web.conf')
    run('systemctl', 'daemon-reload')
    # A start after a failed one counts its restarts from zero.
    subprocess.run(['systemctl', 'reset-failed', *SERVICES], capture_output=True)
    run('systemctl', 'enable', '--now', *SERVICES)
    healthy()


def stop():
    if (UNITS / 'dm@.service').exists():
        run('systemctl', 'disable', '--now', *SERVICES)


def containers(*options):
    """The names of DM's containers that run, or with `-a` that are there."""
    names = run('docker', 'ps', '--format', '{{.Names}}', *options).split() if shutil.which('docker') else []
    return [name for name in CONTAINERS if name in names]


def start_containers(env):
    """Back to the last container version, which would play the speech kept compressed since as if it were WAV."""
    try:  # Forgotten speech is rendered again when someone listens. Before 0065 there is no such column.
        psql(env, "DELETE FROM dm.speech_audio WHERE to_jsonb(speech_audio) ->> 'encoding' = 'opus'")
    except RuntimeError as error:
        print(f'Compressed speech is still cached: {error}')
    run('docker', 'start', *CONTAINERS)
    (BASE / 'current').unlink(missing_ok=True)


def install(stage, revision):
    release = unpack(stage, revision)
    runs_here(release)
    prepare()
    env = database()
    before, replaced = pointed('current'), containers()
    if before is None and replaced != CONTAINERS:
        raise RuntimeError('Expected a release or the three running containers to replace')
    try:
        if replaced:
            run('docker', 'stop', '--time', '30', *replaced)
        stop()
        migrate(release, env)
        start(release)
    except BaseException:
        stop()
        start(before) if before else start_containers(env)
        raise
    if before not in (None, release):
        point('previous', before)
    kept = {release, pointed('previous')}
    others = [path for path in (BASE / 'releases').iterdir() if path not in kept]
    for old in sorted(others, key=lambda path: path.stat().st_mtime, reverse=True)[KEPT - len(kept):]:
        shutil.rmtree(old)
    print(json.dumps({'revision': revision, 'healthy': True, 'previous': before.name if before else 'containers'}))


def rollback():
    now, before = pointed('current'), pointed('previous')
    if now is None or (before is None and containers('-a') != CONTAINERS):
        raise RuntimeError('There is nothing before this release to return to')
    env = None if before else database()
    stop()
    if before is None:
        start_containers(env)
        print(json.dumps({'revision': 'containers', 'previous': now.name}))
        return
    try:
        start(before)
    except BaseException:
        stop()
        start(now)
        raise
    point('previous', now)
    print(json.dumps({'revision': before.name, 'healthy': True, 'previous': now.name}))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    command = commands.add_parser('install')
    command.add_argument('--stage', type=Path, required=True)
    command.add_argument('--revision', required=True)
    commands.add_parser('rollback')
    args = parser.parse_args()
    if os.geteuid() != 0:
        parser.error('run it as root, on the host')
    if args.command == 'rollback':
        rollback()
    elif not re.fullmatch(r'[0-9a-f]{40}', args.revision):
        parser.error('--revision is the full commit')
    else:
        install(args.stage, args.revision)

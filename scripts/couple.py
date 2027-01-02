"""Couplage privé des images attestées et restauration sur des volumes jetables."""

import http.client
import io
import json
import os
import re
import secrets
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
from pathlib import Path

owner = "banc-portail-" + secrets.token_hex(8)
label = "local.next.portail.banc"
host = "portail.invalid"
key = secrets.token_hex(32)
user = "prive-" + secrets.token_hex(9)
password = secrets.token_urlsafe(27)
base = {
    k: os.environ[k]
    for k in ("PATH", "HOME", "DOCKER_CONFIG", "DOCKER_CONTEXT", "DOCKER_DEFAULT_PLATFORM")
    if k in os.environ
}
env = dict(
    base,
    PORTAL_PROBE_KEY=key,
    PORTAL_SETTINGS_USER=user,
    PORTAL_SETTINGS_PASSWORD=password,
    PORTAL_SETTINGS_ORIGIN="https://" + host,
)
phase = "préparation"
resources = []
arch = os.environ.get("DOCKER_DEFAULT_PLATFORM", "").split("/")[-1]
context = base.get("DOCKER_CONTEXT", "")
cookie = ""
timeout = 40
volumes = set()


common = [
    "--pull=never",
    "--network=none",
    "--read-only",
    "--cap-drop=ALL",
    "--security-opt=no-new-privileges",
    "--user",
    "1000:1000",
    "--pids-limit=64",
    "--memory=128m",
    "--tmpfs",
    "/tmp:rw,noexec,nosuid,nodev,size=16m,mode=1777",
    "--label",
    label + "=" + owner,
]


def stop(signum, _frame):
    raise SystemExit(128 + signum)


def check(ok, message):
    if not ok:
        raise RuntimeError(message)


def docker(*args, data=b"", fail=True):
    p = subprocess.run(
        ["docker", "--context", context, *args],
        env=env if args[0] == "run" else base,
        input=data,
        capture_output=True,
        timeout=timeout,
    )
    if fail:
        check(p.returncode == 0, "échec Docker " + args[0] + " (" + str(p.returncode) + ")")
    return p


def read(*args):
    return docker(*args).stdout.decode().strip()


def owned(kind, rid):
    return (
        read(
            kind,
            "inspect",
            "-f",
            '{{index .Labels "' + label + '"}}'
            if kind != "container"
            else '{{index .Config.Labels "' + label + '"}}',
            rid,
        )
        == owner
    )


def remember(kind, rid):
    check(re.fullmatch("[a-f0-9]{64}", rid), "référence non valide")
    resources.append((kind, rid))
    check(owned(kind, rid), "propriétaire non confirmé")
    return rid


def start(image, probe):
    role = "sonde" if probe else "web"
    params = [
        "run",
        "--pull=never",
        "-d",
        "--name",
        owner + "-" + role,
        "--label",
        label + "=" + owner,
        "--user",
        "1000:1000",
        "--read-only",
        "--cap-drop=ALL",
        "--security-opt=no-new-privileges",
        "--network",
        net,
        "--pids-limit",
        "24" if probe else "64",
        "--memory",
        "48m" if probe else "128m",
        "-e",
        "PORTAL_PROBE_KEY",
        "-e",
        "PORTAL_SMART_COUNT=0",
    ]
    if probe:
        params += ["--network-alias", "next-sonde", image]
    else:
        params += [
            "--tmpfs",
            "/tmp:rw,noexec,nosuid,nodev,size=16m,mode=1777",
            "--tmpfs",
            "/out:rw,noexec,nosuid,nodev,size=1280m,uid=1000,gid=1000,mode=0700",
            "--tmpfs",
            "/appdata:rw,noexec,nosuid,nodev,size=32m,uid=1000,gid=1000,mode=0700",
            "-e",
            "PORTAL_MODULES=clock,alerts",
            "-e",
            "PORTAL_SETTINGS_USER",
            "-e",
            "PORTAL_SETTINGS_PASSWORD",
            "-e",
            "PORTAL_SETTINGS_ORIGIN",
        ]
        params += [image, "--network"]
    rid = remember("container", read(*params))
    row = json.loads(read("container", "inspect", rid))[0]
    cfg = row["HostConfig"]
    check(
        row["Image"] == image
        and row["Config"]["User"] == "1000:1000"
        and cfg["ReadonlyRootfs"]
        and cfg["CapDrop"] == ["ALL"]
        and not cfg["CapAdd"]
        and not cfg["Privileged"]
        and not cfg["Devices"]
        and not cfg["Binds"]
        and not cfg["PortBindings"]
        and not row["Mounts"]
        and cfg["PidMode"] != "host"
        and any(s.startswith("no-new-privileges") for s in cfg["SecurityOpt"])
        and list(row["NetworkSettings"]["Networks"]) == [owner],
        "isolation " + role,
    )
    return rid


class Reply:
    def __init__(self, data):
        self.data = data

    def makefile(self, mode):
        return io.BytesIO(self.data)


def request(path, status=200, payload=None, csrf=None):
    raw = json.dumps(payload) if payload is not None else ""
    headers = ["Host: " + host, "Connection: close", "Sec-Fetch-Site: same-origin"]
    if cookie:
        headers.append("Cookie: " + cookie)
    if raw:
        headers += ["Origin: https://" + host, "Content-Type: application/json"]
    if csrf:
        headers.append("X-CSRF-Token: " + csrf)
    # Le client HTTP déjà fourni par l’image gère la fin du message.
    # Les identifiants fictifs passent uniquement sur stdin.
    config = "".join("header = " + json.dumps(h) + "\n" for h in headers)
    if raw:
        config += "data = " + json.dumps(raw) + "\n"
    data = docker(
        "exec",
        "-i",
        web,
        "curl",
        "-q",
        "-sS",
        "--raw",
        "--include",
        "--max-time",
        "7",
        "--noproxy",
        "*",
        "--config",
        "-",
        "http://127.0.0.1:8080" + path,
        data=config.encode(),
    ).stdout
    check(len(data) <= 524288, "réponse excessive")
    response = http.client.HTTPResponse(Reply(data))
    response.begin()
    check(response.status == status, path + " HTTP " + str(response.status) + " au lieu de " + str(status))
    if path.startswith(("/monitoring", "/api/monitoring", "/api/alertes")):
        check("no-store" in response.getheader("cache-control", ""), "cache du suivi")
    return response.read(), response


def source_state(page, active, previous=None):
    if not active and any("system" in page.get(k, {}) for k in ("observed", "stale")):
        return False
    if not active and "system" in page:
        return False
    for name in ("cpu", "ram"):
        row = page["status"][name]
        at = row["attempt"]
        success = row["lastSuccess"]
        if type(at) is not int or at <= 0 or row["state"] != ("fresh" if active else "unavailable"):
            return False
        if previous is not None and at <= previous[name]["attempt"]:
            return False
        if active:
            value = page.get("system", {}).get(name)
            if type(value) not in (int, float) or not 0 <= value <= 100:
                return False
            if type(success) is not int or not 0 < success <= at:
                return False
            if previous is not None and success <= previous[name]["attempt"]:
                return False
        elif previous is None:
            if success is not None:
                return False
        elif type(success) is not int or not previous[name]["lastSuccess"] <= success < at:
            return False
    return True


def verify_public(active, previous=None):
    # La publication publique suit la lecture privée. Attendre la transition,
    # sans accepter la trame du cycle précédent ni des chiffres de substitution.
    end = time.monotonic() + 46
    public = bytearray()
    while True:
        body, _ = request("/cadrans.json")
        public.extend(body)
        page = json.loads(body)
        check(
            not {"_monitoring", "host", "sensors", "raid", "disks", "raidSmart", "containers"} & page.keys()
            and "raid" not in page["status"]
            and "host" not in page.get("system", {}),
            "projection non conforme",
        )
        if source_state(page, active, previous):
            break
        check(time.monotonic() < end, "état public CPU/RAM incohérent")
        time.sleep(2)
    positions = json.loads(request("/api/positions")[0])["positions"]
    check(
        len(positions) == 37
        and positions[0] == "cpu"
        and positions[1] == "sun"
        and positions[14] == "date"
        and positions[18] == "clock"
        and "raid" not in positions
        and "ram" not in positions,
        "grille non conforme",
    )
    return public, page["status"]


def private(path):
    return json.loads(request("/api/monitoring/" + path)[0])


def host_state(expected, seconds):
    end = time.monotonic() + seconds
    while True:
        cpu = private("cpu")
        state = cpu.get("host", {}).get("state")
        if state == expected:
            return cpu
        check(time.monotonic() < end, "état sonde " + str(state) + ", attendu " + expected)
        time.sleep(2)


def cleanup():
    ok = True
    for kind, rid in reversed(resources):
        try:
            check(owned(kind, rid), "ressource étrangère")
            if kind == "container":
                docker("container", "rm", "-f", rid)
            else:
                docker(kind, "rm", rid)
        except Exception:
            print("À contrôler sur le banc", kind, rid, file=sys.stderr)
            ok = False
    return ok


# Les volumes ne contiennent que la configuration fictive de cette exécution.
def inspect(kind, name):
    return json.loads(read(kind, "inspect", name))[0]


def verify_volume(name):
    item = inspect("volume", name)
    check(
        name in volumes
        and item["Name"] == name
        and item["Driver"] == "local"
        and not item["Options"]
        and item["Labels"].get(label) == owner,
        "volume extérieur",
    )


def make_volume():
    name = owner + "-" + str(len(volumes))
    check(
        read("volume", "create", "--driver", "local", "--label", label + "=" + owner, name) == name,
        "création du volume",
    )
    resources.append(("volume", name))
    volumes.add(name)
    verify_volume(name)
    return name


def mount(volume, target, readonly=False):
    verify_volume(volume)
    return ["--mount", "type=volume,source=" + volume + ",target=" + target + (",readonly" if readonly else "")]


def file_op(volume, command, target=None, raw=False):
    args = ["run", "--rm", *common, *mount(volume, "/appdata", True)]
    if target:
        check(volume != target, "copie sur la source")
        args.extend(mount(target, "/out"))
    args.extend(["--entrypoint", "sh", portal_id, "-eu", "-c", "cd /appdata\n" + command])
    output = docker(*args).stdout
    return output if raw else output.decode().strip()


def inventory(volume):
    text = file_op(
        volume,
        """find . ! -type f ! -type d -print > /tmp/other
test ! -s /tmp/other
find . -type f -print | LC_ALL=C sort | while read -r name; do
    test "$(stat -c '%u:%g:%a' "$name")" = 1000:1000:600
    sha256sum "$name"
done""",
    )
    entries = {}
    for item in text.splitlines():
        digest, name = item.split("  ./", 1)
        check(re.fullmatch("[a-f0-9]{64}", digest) and name not in entries, "inventaire")
        entries[name] = digest
    check({"config.yaml", "portail.sqlite3", ".portal.lock"} <= entries.keys(), "fichiers absents")
    return entries


def clone(volume, saved):
    check(inventory(volume) == saved, "source altérée")
    target = make_volume()
    file_op(volume, 'test -z "$(ls -A /out)"\ncp -a . /out/', target)
    check(inventory(target) == saved, "copie altérée")
    return target


def databases(volume, modern):
    names = ["portail.sqlite3"] + (["monitoring.sqlite3"] if modern else [])
    for name in names:
        data = file_op(volume, "cat " + name, raw=True)
        # Python 3.9 n’expose pas sqlite3.Connection.deserialize.
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / name
            path.write_bytes(data)
            db = sqlite3.connect(path.as_uri() + "?mode=ro&immutable=1", uri=True)
            db.execute("pragma query_only=on")
            db.execute("pragma trusted_schema=off")
            check(db.execute("pragma quick_check").fetchall() == [("ok",)], "intégrité SQLite")
            if name == "monitoring.sqlite3":
                check(db.execute("pragma application_id").fetchone() == (0x4E504D31,), "identité historique")
                count, first, last = db.execute("select count(*),min(ts),max(ts) from points").fetchone()
                check(count and first >= started - 15 and last <= time.time() + 15, "échantillon étranger")
                print("Historique", count, "mesures de banc,", len(data), "octets", flush=True)
            else:
                schema = db.execute("pragma user_version").fetchone()[0]
            db.close()
    return schema


def verify_container(cid):
    item = inspect("container", cid)
    check(
        ("container", cid) in resources and item["Id"] == cid and item["Config"]["Labels"][label] == owner,
        "conteneur étranger",
    )
    return item


def launch(image, volume, modern):
    modules = "clock" if modern else "clock,github"
    cid = read(
        "run",
        "-d",
        *common,
        *mount(volume, "/appdata"),
        "--tmpfs",
        "/out:rw,noexec,nosuid,nodev,size=1280m,uid=1000,gid=1000,mode=0700",
        "-e",
        "PORTAL_MODULES=" + modules,
        "-e",
        "NEXT_LINK_GITHUB=https://example.invalid/projet/",
        image,
        "--network",
    )
    check(re.fullmatch("[a-f0-9]{64}", cid), "ID absent")
    remember("container", cid)
    item = verify_container(cid)
    cfg = item["HostConfig"]
    check(
        item["Image"] == image
        and cfg["NetworkMode"] == "none"
        and cfg["ReadonlyRootfs"]
        and not cfg["Binds"]
        and not cfg["Devices"]
        and not cfg["Privileged"]
        and cfg["CapDrop"] == ["ALL"]
        and len(item["Mounts"]) == 1
        and item["Mounts"][0]["Name"] == volume,
        "isolation",
    )
    end = time.monotonic() + 35
    while docker("exec", cid, "portal-start", "--health", fail=False).returncode:
        check(time.monotonic() < end, "démarrage")
        time.sleep(1)

    def get(path):
        return json.loads(read("exec", cid, "wget", "-q", "-T", "3", "-O", "-", "http://127.0.0.1:8080/" + path))

    positions = get("api/positions")["positions"]
    check(
        len(positions) == 37
        and positions[18] == "clock"
        and "raid" not in positions
        and "github" in positions
        and (not modern or positions[14] == "date")
        and "ram" not in positions,
        "grille ou raccourci perdu",
    )
    check(get("modules/github/module.json")["url"] == "https://example.invalid/projet/", "lien perdu")
    if modern:
        check(
            [positions[i] for i in [0, 1, 4, 6, 9]] == ["cpu", "sun", "storage", "moon", "tonight"], "grille gérée"
        )
        check(source_state(get("cadrans.json"), False), "mesure CPU/RAM sans Sonde")
    else:
        check(not set(positions).intersection(["sun", "cpu", "storage", "moon", "tonight"]), "grille initiale")
    read("exec", cid, "next-portal", "--check-config", "/appdata/config.yaml")
    read("stop", "-t", "10", cid)
    finish = verify_container(cid)
    check(not finish["State"]["OOMKilled"] and finish["State"]["ExitCode"] == 0, "arrêt non propre")
    return positions


try:
    for sig in (signal.SIGHUP, signal.SIGTERM, signal.SIGINT):
        signal.signal(sig, stop)
    check(
        base.get("DOCKER_DEFAULT_PLATFORM") in ("linux/arm64", "linux/amd64")
        and context
        and not os.environ.get("DOCKER_HOST"),
        "contexte incorrect",
    )
    check(
        read("context", "inspect", "-f", "{{.Endpoints.docker.Host}}", context).startswith("unix:///"),
        "moteur hors banc local",
    )
    portal_id, probe_id, revision, version = sys.argv[1:]
    prior = json.loads(Path(__file__).with_name("rollback-release.json").read_text())
    ref = prior["image"] + "@" + prior["platforms"][arch]
    old = inspect("image", ref)["Id"]
    check(
        re.fullmatch("[a-f0-9]{40}", revision)
        and revision != prior["revision"]
        and prior["version"] == "0.4.0"
        and len({portal_id, probe_id, old}) == 3,
        "référence ou révision",
    )
    for image, sha, release in [
        (old, prior["revision"], prior["version"]),
        (portal_id, revision, version),
        (probe_id, revision, version),
    ]:
        check(re.fullmatch("sha256:[0-9a-f]{64}", image), "ID obligatoire")
        x = inspect("image", image)
        labels = x["Config"]["Labels"]
        check(
            x["Id"] == image
            and x["Architecture"] == arch
            and x["Os"] == "linux"
            and labels["org.opencontainers.image.revision"] == sha
            and labels["org.opencontainers.image.version"] == release,
            "image ou version",
        )
    phase = "réseau privé"
    net = remember("network", read("network", "create", "--internal", "--label", label + "=" + owner, owner))
    check(read("network", "inspect", "-f", "{{.Internal}}", net) == "true", "réseau non interne")
    phase = "démarrage"
    probe = start(probe_id, True)
    web = start(portal_id, False)
    start_time = time.monotonic()
    while docker("exec", web, "portal-start", "--health", fail=False).returncode:
        check(time.monotonic() - start_time < 40, "santé du Portail")
        time.sleep(1)
    phase = "anonyme"
    public, available = verify_public(True)
    for path in ["/monitoring", "/api/monitoring/cpu", "/monitoring/app.js", "/api/alertes"]:
        request(path, 401)
    print(arch, "· isolation, grille et refus anonymes OK", flush=True)
    phase = "session"
    login, headers = request(
        "/api/reglages/login", payload={"utilisateur": user, "mot_de_passe": password, "appareil_prive": True}
    )
    cookie = headers.getheader("set-cookie", "").split(";")[0]
    check(
        cookie.startswith("__Host-reglages=")
        and all(
            part in headers.getheader("set-cookie").lower()
            for part in ("secure", "httponly", "samesite=strict", "max-age=604800", "path=/")
        ),
        "propriétés de session",
    )
    csrf = json.loads(login)["csrf"]
    request("/monitoring")
    request("/api/alertes")
    request("/api/monitoring/raid", 404)
    request("/api/monitoring/cpu/busy/61j", 400)
    # Une Sonde encore en démarrage peut avoir manqué le premier point SQLite.
    until = time.monotonic() + 75
    series = private("ram/percent/60d")
    while not series["points"] and time.monotonic() < until:
        time.sleep(3)
        series = private("ram/percent/60d")
    check(
        0 < len(series["points"]) <= 4096 and series["to"] - series["from"] == 60 * 86400,
        "fenêtre historique réelle",
    )
    phase = "télémétrie"
    cpu = host_state("current", 46)
    net_view = private("network")
    check(
        net_view["host"]["state"] == "current"
        and cpu["host"]["at"] > 0
        and "uptime" in cpu["host"]
        and "sensors" in cpu["host"],
        "trame incomplète",
    )
    check(isinstance(private("ram")["values"]["percent"], (int, float)), "RAM absente")
    check(not private("storage")["values"], "capacité physique par défaut")
    check(
        read("exec", web, "stat", "-c", "%u:%g:%a", "/appdata/monitoring.sqlite3") == "1000:1000:600",
        "droits de la base",
    )
    print(arch, "· session, sonde signée, RAM, historique privé et absence de volume OK", flush=True)
    phase = "perte de source"
    check(owned("container", probe), "sonde étrangère")
    docker("stop", "-t", "2", probe)
    lost = host_state("unavailable", 90)
    check(
        lost["at"] is None
        and not lost["values"]
        and not private("ram")["values"]
        and not private("network")["values"],
        "repli trompeur après coupure",
    )
    body, unavailable = verify_public(False, available)
    public += body
    check(private("ram/percent/60d")["points"], "historique perdu pendant la panne")
    phase = "reprise de la Sonde"
    check(owned("container", probe), "sonde étrangère")
    docker("start", probe)
    body, _ = verify_public(True, unavailable)
    public += body
    resumed = host_state("current", 46)
    check(
        resumed["host"]["at"] > cpu["host"]["at"]
        and "busy" in resumed["values"]
        and "percent" in private("ram")["values"],
        "mesures non renouvelées après reprise",
    )
    phase = "confidentialité"
    for rid in (web, probe):
        out = docker("logs", rid)
        public += out.stdout + out.stderr
    check(
        not any(s.encode() in public for s in [key, password, user, cookie, csrf]),
        "fuite dans la vue ou les journaux",
    )
    phase = "révocation"
    request("/api/reglages/logout", 204, {}, csrf)
    request("/api/monitoring/cpu", 401)
    request("/api/alertes", 401)
    print(arch, "· perte et reprise de la source, confidentialité et révocation OK", flush=True)
    check(owned("container", web), "portail étranger")
    docker("stop", "-t", "10", web)
    phase = "installation 0.4.0"
    source = make_volume()
    original = launch(old, source, False)
    before = inventory(source)
    check("monitoring.sqlite3" not in before, "historique préalable")
    schema = databases(source, False)
    print("0.4.0 · grille, raccourci, configuration et SQLite OK", flush=True)
    phase = "passage " + version
    copy = clone(source, before)
    started = time.time()
    migrated = launch(portal_id, copy, True)
    modern = inventory(copy)
    check(
        modern["config.yaml"] == before["config.yaml"] and databases(copy, True) == schema,
        "reprise du YAML ou du schéma",
    )
    print(
        version + " · configuration conservée, schéma applicatif inchangé, grille et historique neuf OK",
        flush=True,
    )
    phase = "restauration " + version
    restored = clone(copy, modern)
    check(
        launch(portal_id, restored, True) == migrated and databases(restored, True) == schema,
        "perte sur restauration",
    )
    phase = "repli 0.4.0"
    rollback = clone(source, before)
    check(launch(old, rollback, False) == original and databases(rollback, False) == schema, "repli")
    check(inventory(source) == before and inventory(copy) == modern, "source ou sauvegarde modifiée")
    print("Restauration " + version + ", repli 0.4.0 et intégrité des deux sauvegardes OK", flush=True)
except Exception as error:
    print(
        "Arrêt · " + phase + " · " + (str(error) if isinstance(error, RuntimeError) else type(error).__name__),
        file=sys.stderr,
    )
    sys.exit(1)
finally:
    if not cleanup():
        sys.exit(2)

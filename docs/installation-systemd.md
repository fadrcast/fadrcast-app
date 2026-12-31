# Installer avec systemd

Pour un serveur Linux sans Docker. Il faut Liquidsoap 2.4 et Icecast 2.5 : les versions fournies par les distributions sont souvent plus anciennes. Voir [liquidsoap.info](https://www.liquidsoap.info/doc-2.4.7/install.html) et [icecast.org](https://icecast.org/download/). Pour la machine, voir la [configuration requise](installation-docker.md#configuration-requise).

## 1. Compiler

Il faut [Rust](https://rustup.rs) 1.99 ou plus récent, Node.js 24 et un compilateur C (`build-essential` sous Debian et Ubuntu).

```sh
git clone https://github.com/fadrcast/fadrcast-app.git
cd fadrcast-app
(cd web && npm ci && npm run build)
cargo build --release
sudo install target/release/fadrcast /usr/local/bin/fadrcast
```

L'interface est incluse dans le binaire : construisez-la avant de compiler, sinon elle sera absente.

## 2. Préparer les dossiers

```sh
sudo useradd --system --home-dir /var/lib/fadrcast --create-home --shell /usr/sbin/nologin fadrcast
sudo chmod 755 /var/lib/fadrcast
sudo -u fadrcast mkdir -m 700 /var/lib/fadrcast/storage
sudo -u fadrcast mkdir /var/lib/fadrcast/{storage/app,data,media}
sudo install -o fadrcast -m 600 .env.example /var/lib/fadrcast/.env
```

Modifiez ensuite `/var/lib/fadrcast/.env` :

```sh
APP_ENV=production
APP_DEBUG=false
APP_URL=https://radio.example.com
STREAM_URL=https://radio.example.com
LIQUIDSOAP_COMMAND=liquidsoap
# Deux mots de passe différents, chacun obtenu avec : openssl rand -hex 24
ICECAST_SOURCE_PASSWORD=
ICECAST_ADMIN_PASSWORD=
```

Le dossier `storage` contient la base : lui seul est fermé aux autres comptes du serveur.

Puis créez la clé de l'application et la configuration d'Icecast :

```sh
cd /var/lib/fadrcast
sudo -u fadrcast APP_BASE_PATH=/var/lib/fadrcast fadrcast key:generate
sudo -u fadrcast APP_BASE_PATH=/var/lib/fadrcast fadrcast icecast:config
```

## 3. Créer les services

`/etc/systemd/system/fadrcast.service` :

```ini
[Unit]
Description=Fadrcast
After=network-online.target
Wants=network-online.target

[Service]
User=fadrcast
WorkingDirectory=/var/lib/fadrcast
Environment=APP_BASE_PATH=/var/lib/fadrcast
ExecStart=/usr/local/bin/fadrcast
Restart=always
RestartSec=2

[Install]
WantedBy=multi-user.target
```

`/etc/systemd/system/fadrcast-icecast.service` :

```ini
[Unit]
Description=Icecast de Fadrcast
After=network-online.target
Wants=network-online.target

[Service]
User=fadrcast
ExecStart=/usr/bin/icecast -c /var/lib/fadrcast/data/icecast/icecast.xml
Restart=always
RestartSec=2

[Install]
WantedBy=multi-user.target
```

`/etc/systemd/system/fadrcast-standby.service`, qui garde les auditeurs connectés pendant une coupure ([son de secours](exploitation.md#son-de-secours)) :

```ini
[Unit]
Description=Son de secours de Fadrcast
After=fadrcast.service fadrcast-icecast.service

[Service]
User=fadrcast
WorkingDirectory=/var/lib/fadrcast
Environment=APP_BASE_PATH=/var/lib/fadrcast
ExecStart=/usr/local/bin/fadrcast standby
Restart=always
RestartSec=2
# Il attend le retour de la radio avant de s'arrêter.
TimeoutStopSec=60

[Install]
WantedBy=multi-user.target
```

Le programme Icecast s'appelle `icecast2` dans certaines distributions. Si un service Icecast est déjà installé avec le paquet, arrêtez-le : il occupe le même port.

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now fadrcast fadrcast-icecast fadrcast-standby
```

## 4. Créer votre compte

```sh
sudo journalctl -u fadrcast | grep code=
```

Ouvrez l'adresse d'`APP_URL` et entrez ce code. Le reste est comme [avec Docker](installation-docker.md#3-passer-à-lantenne) ; la musique va dans le dossier de la station, sous `/var/lib/fadrcast/media`.

L'adresse doit d'abord être servie par un [reverse proxy](https.md) : Fadrcast et Icecast n'écoutent que sur `127.0.0.1`.

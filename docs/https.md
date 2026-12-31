# HTTPS et adresse publique

Fadrcast n'ouvre pas son interface sur Internet : un reverse proxy la publie en HTTPS. Le flux passe par la même adresse, sous `/stream/`. Sans HTTPS, les navigateurs refusent de lire le flux depuis une page sécurisée.

Dans les exemples, l'adresse est `radio.example.com`. Réglez d'abord :

```sh
APP_URL=https://radio.example.com
STREAM_URL=https://radio.example.com
```

Le flux d'une station est alors à une adresse comme `https://radio.example.com/stream/ma-radio`, donnée dans ses réglages.

## Avec Caddy

Caddy obtient et renouvelle le certificat tout seul.

```
radio.example.com {
	@flux path /stream/*
	handle @flux {
		reverse_proxy 127.0.0.1:8000
	}
	handle {
		request_body {
			max_size 500MB
		}
		reverse_proxy 127.0.0.1:8080
	}
}
```

## Avec nginx

Le certificat vient par exemple de certbot.

```nginx
server {
    # HTTP/2 : sans lui, un navigateur ne garde que 6 connexions vers la radio, tous onglets confondus.
    listen 443 ssl http2;
    server_name radio.example.com;
    ssl_certificate     /etc/letsencrypt/live/radio.example.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/radio.example.com/privkey.pem;

    proxy_set_header Host $host;
    proxy_set_header X-Forwarded-For $remote_addr;
    proxy_set_header X-Forwarded-Proto $scheme;
    proxy_http_version 1.1;
    proxy_buffering off;

    # Le flux ne finit jamais : pas de délai, pas de tampon.
    location /stream/ {
        proxy_pass http://127.0.0.1:8000;
        proxy_read_timeout 1h;
    }

    location / {
        proxy_pass http://127.0.0.1:8080;
        client_max_body_size 500m;
    }
}
```

`proxy_buffering off` compte : sinon, l'écran d'antenne n'est plus mis à jour en direct.

## Adresse réelle des auditeurs

Les statistiques reconnaissent un auditeur à son adresse IP, hachée. Derrière un proxy, Fadrcast et Icecast la lisent dans l'en-tête `X-Forwarded-For`, mais seulement s'ils font confiance au proxy. Sinon, tous les auditeurs semblent n'être qu'une seule personne.

- Proxy sur la même machine, Fadrcast avec systemd : rien à faire.
- Proxy sur la même machine, Fadrcast avec Docker : rien à faire, `compose.yml` s'en charge.
- Proxy ailleurs : mettez son adresse dans `TRUSTED_PROXIES`, puis appliquez la [configuration d'Icecast](configuration.md#appliquer-un-changement).

Pour vérifier, écoutez depuis deux connexions différentes, par exemple un ordinateur et un téléphone en 4G. Après quelques minutes, **Statistiques** doit compter deux auditeurs.

## Pare-feu

Ouvrez 80 et 443. Avec Docker, le port 8000 est aussi ouvert, pour les lecteurs qui ne passent pas par le proxy. Pour le fermer : `STREAM_PORT=127.0.0.1:8000`.

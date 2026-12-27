# Prendre l'antenne en direct

Une personne autorisée peut interrompre le programme avec un logiciel de diffusion. À son départ, l'automatisation reprend.

## Autoriser quelqu'un

Dans **Réglages**, onglet **DJ**, un administrateur de l'équipe ajoute un DJ : un nom, un identifiant et un mot de passe. Ce compte ne vaut que pour cette station et ne donne pas accès à l'interface.

Il faut aussi que le port des directs soit ouvert à cette personne :

- avec systemd, `LIVE_PORT=8005` et `LIVE_BIND=0.0.0.0` ;
- avec Docker, `DJ_PORT=8005`.

Ce port n'est pas chiffré : le mot de passe y passe en clair. Donnez à chacun son propre mot de passe, qui ne sert nulle part ailleurs, et passez par un VPN si vous le pouvez.

## Régler le logiciel

| Réglage | Valeur |
|---|---|
| Type de serveur | Icecast 2 |
| Adresse | celle du serveur, sans `https://` |
| Port | `8005` |
| Point de montage | celui affiché dans les réglages de la station, le même que son flux : `/stream/ma-radio` |
| Utilisateur et mot de passe | ceux du DJ |
| Format | MP3 ou Ogg Vorbis, 128 kb/s ou plus |

Dans BUTT, l'identifiant va dans « Icecast user ». Dans Mixxx, dans « Login ».

L'antenne bascule deux ou trois secondes après la connexion. Si le micro reste muet, l'écran d'antenne le signale, mais ne coupe pas la personne.

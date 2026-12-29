# Piloter une station avec un assistant IA (MCP)

Fadrcast contient un serveur [MCP](https://modelcontextprotocol.io). Un assistant compatible, comme Claude Code, peut alors gérer la station à votre demande : « fais une playlist calme pour la nuit », « ajoute ce flash à 8 h », « quels titres font partir les auditeurs ? ».

Fadrcast ne contient aucune IA et n'envoie rien de lui-même à un fournisseur. Ce que l'assistant lit avec ses outils part en revanche chez le fournisseur de cet assistant.

## Créer une clé

Dans **Réglages > Assistant IA**, **Créer une clé**. Il faut être administrateur de l'équipe.

- Une clé ouvre **une seule station**. Pour deux stations, créez deux clés.
- **Lecture** : consulter la bibliothèque, la programmation, l'historique et les statistiques. **Lecture et modification** : en plus, les changer.
- La clé n'est affichée qu'une fois. Supprimez-la pour couper l'accès.
- Elle agit au nom de la personne qui l'a créée, et cesse de fonctionner si cette personne quitte l'équipe. Changer de mot de passe ne la supprime pas.

## Brancher l'assistant

L'adresse est celle de l'interface suivie de `/mcp`, et la clé passe dans l'en-tête `Authorization`.

```sh
claude mcp add --transport http fadrcast https://radio.example.com/mcp --header "Authorization: Bearer fdr_…"
```

Prenez l'adresse publique même si l'assistant tourne sur le serveur de la radio : quand `APP_URL` est réglé, l'adresse locale (`127.0.0.1`) répond « 400 Bad Request ». Un assistant en ligne, comme claude.ai, se connecte depuis les serveurs de son fournisseur : l'adresse doit lui être accessible, en HTTPS. L'authentification OAuth n'existe pas.

## Ce que l'assistant peut faire

| Domaine | Lecture | Modification |
|---|---|---|
| Antenne | titre en cours, historique | |
| Bibliothèque | recherche, détail d'un titre, analyse du dossier | titre, artiste, album, genre, catégorie, périodes des publicités, dates des chroniques, envoi de fichiers |
| Playlists | liste et contenu | créer, renommer, remplir, réordonner |
| Programmation | clocks, planning, interruptions | créer et modifier, mettre une interruption en pause |
| Statistiques | audience, réaction aux programmes, auditeurs en ce moment | |

**Impossible avec une clé** : supprimer (titre, playlist, clock, créneau, interruption), démarrer ou arrêter la station, passer un titre, changer les réglages, les DJ, les pays, les comptes et les équipes.

Les changements faits par l'assistant s'entendent comme ceux de l'interface, après le titre en cours. Il n'y a pas d'annulation : avec une clé qui modifie, relisez ce qu'il propose avant de le laisser faire.

## Envoyer des fichiers

Un fichier audio ne peut pas passer par la conversation. L'assistant demande un **lien d'envoi**, valable 15 minutes et une seule fois, puis y envoie les fichiers avec `curl`. Il faut donc un assistant qui peut lancer des commandes sur la machine où sont les fichiers. Un redémarrage du serveur annule les liens en attente.

## Détails techniques

- Transport « Streamable HTTP », sans session, réponses en JSON.
- Les outils appellent l'API de l'interface sous `/api/key/stations/{id}`, avec la même clé : mêmes contrôles, mêmes messages d'erreur. La liste des routes ouvertes est dans [`crates/api/src/mcp/mod.rs`](../crates/api/src/mcp/mod.rs).
- La base ne garde que l'empreinte des clés.

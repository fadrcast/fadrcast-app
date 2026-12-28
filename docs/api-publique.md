# API publique

Pour afficher le titre en cours, les derniers titres et le planning sur un site ou dans une application. Elle est en lecture seule, sans compte ni clé, et appelable depuis n'importe quel site. Elle répond en JSON.

Toutes les adresses commencent par `/api/v1/stations/{station}`, où `{station}` est le numéro de la station : celui que montre l'adresse de ses pages dans l'interface, comme `/stations/1`.

Les adresses complètes de votre station, prêtes à copier, sont dans **Réglages**, onglet **API**.

| Requête | Donne |
|---|---|
| `GET /now` | [le titre en cours](#titre-en-cours), et l'heure du suivant |
| `GET /history` | [les derniers titres](#derniers-titres), sans jingles, publicités ni comblages |
| `GET /schedule` | [le planning](#planning) : les programmes et leurs interruptions |

Les dates données sont au format ISO 8601, avec le décalage horaire de la station : `2026-01-05T10:00:00+01:00`. En JavaScript, `new Date(…)` les lit telles quelles.

## Titre en cours

```sh
curl https://radio.example.com/api/v1/stations/1/now
```

```json
{
  "time": "2026-01-05T10:01:12+01:00",
  "on_air": {
    "kind": "music",
    "title": "Sunset",
    "artist": "Kalizo",
    "cover_url": "https://radio.example.com/covers/3f…a1.jpg",
    "started_at": "2026-01-05T10:00:00+01:00",
    "ended_at": null
  },
  "next_at": "2026-01-05T10:03:20+01:00"
}
```

- `time` est l'heure du serveur, pour un compte à rebours juste même si l'horloge du visiteur ne l'est pas.
- `on_air` vaut `null` quand la station n'est pas à l'antenne.
- `kind` vaut `music`, `podcast`, `live`, `jingle`, `ad` (publicité) ou `filler` : quelques secondes d'attente avant un programme à l'heure pile, avec « La suite arrive… » en titre et le nom de la station en artiste.
- `cover_url` est l'image du titre, sinon celle de la station, sinon `null`.
- `next_at` est l'heure prévue du prochain élément, qui peut être un jingle ou une publicité. Elle tient compte du fondu, des interruptions et des créneaux à l'heure pile. Elle vaut `null` pendant un direct, ou si le fichier du titre n'est plus dans la bibliothèque.

`next_at` reste une prévision : quelqu'un peut passer au titre suivant ou prendre l'antenne. Redemandez `/now` à cette heure-là, et au moins toutes les 30 secondes. Si elle est déjà passée, attendez quelques secondes avant de redemander.

## Derniers titres

Du plus récent au plus ancien, avec celui en cours. Les jingles, les publicités et les comblages n'y sont jamais.

| Paramètre | Défaut | Rôle |
|---|---|---|
| `limit` | `20` | nombre de titres, de 1 à 100 |
| `from` | aucun | titres commencés à partir de cette date |
| `to` | aucun | titres commencés avant cette date |

```sh
curl "https://radio.example.com/api/v1/stations/1/history?limit=10&from=2026-01-05T08:00:00&to=2026-01-05T12:00:00"
```

```json
{
  "titles": [
    {
      "kind": "music",
      "title": "Sunset",
      "artist": "Kalizo",
      "cover_url": null,
      "started_at": "2026-01-05T10:00:00+01:00",
      "ended_at": "2026-01-05T10:03:20+01:00"
    }
  ]
}
```

Une date s'écrit `2026-01-05` (à minuit), `2026-01-05T10:00:00` (heure de la station), ou avec un décalage : `2026-01-05T09:00:00Z`. Dans une adresse, le `+` d'un décalage s'écrit `%2B`.

S'il y a plus de titres que `limit`, ce sont les plus récents qui viennent. Pour lire la suite, mettez dans `to` le `started_at` du dernier titre reçu.

## Planning

| Paramètre | Défaut | Rôle |
|---|---|---|
| `from` | aujourd'hui | premier jour, comme `2026-01-05` |
| `days` | `7` | nombre de jours, de 1 à 7 |

```sh
curl "https://radio.example.com/api/v1/stations/1/schedule?from=2026-01-05&days=1"
```

```json
{
  "timezone": "Europe/Paris",
  "programmes": [
    {
      "name": "Matinale",
      "starts_at": "2026-01-05T07:00:00+01:00",
      "ends_at": "2026-01-05T09:00:00+01:00",
      "on_time": true,
      "interruptions": [
        { "name": "Infos", "kind": "podcast", "at": "2026-01-05T08:00:00+01:00", "on_time": true }
      ]
    }
  ]
}
```

- Un programme porte le nom de sa clock. Les programmes se suivent sans trou : entre deux créneaux vient la clock par défaut de la station. Sans clock par défaut, `name` vaut `null` : toute la musique de la bibliothèque passe.
- Un créneau est donné en entier, même s'il a commencé la veille ou finit le lendemain de la période.
- `on_time` vaut `true` quand le programme ou l'interruption coupe le titre en cours à l'heure pile, `false` quand il attend sa fin.
- `kind`, pour une interruption, dit ce qu'elle passe : `music`, `jingle`, `podcast` ou `ad`.
- Seules les interruptions actives sont données, sauf celles où **Visible dans l'API publique** est décoché.

C'est le planning tel qu'il est réglé maintenant, même pour une date passée. Une interruption peut ne pas avoir lieu, par exemple pendant un direct.

**Les noms des clocks et des interruptions deviennent donc publics.** Évitez d'y écrire ce qui ne regarde que l'équipe, comme le tarif d'un annonceur, ou décochez **Visible dans l'API publique** dans l'interruption.

## Limites et erreurs

Chaque adresse IP a droit à 120 requêtes par minute. Une erreur contient toujours `message`, en anglais.

| Code | Sens |
|---|---|
| 404 | cette station n'existe pas |
| 422 | paramètre refusé ; `errors` dit lequel |
| 429 | trop de requêtes ; l'en-tête `Retry-After` dit combien de secondes attendre |

Ces réponses peuvent gagner des champs. Ceux décrits ici ne changeront pas sous `/api/v1`.

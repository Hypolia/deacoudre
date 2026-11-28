# Hypolia Dé à coudre

Mini-jeu Dé à coudre : arène générée dans un monde vide, HUD, heartbeat orchestrateur, retour au hub.

Images publiées :

- `ghcr.io/hypolia/deacoudre` : le plugin, lancé en sidecar à côté du serveur.
- `ghcr.io/hypolia/deacoudre-server` : rspigot avec le template de `server/`.

Dépend de [`hypolia/sdk`](https://github.com/hypolia/sdk), cloné dans `../sdk` et figé par `sdk.ref`, et de rspigot, attendu dans `/opt/minecraft/dev/rspigot` et figé par `rspigot.ref`.

## Lancer en local

Serveur rspigot (`:25569`, gRPC `:25583`) :

```bash
/opt/minecraft/dev/rspigot/target/release/rspigot --world-dir ./server
```

Plugin :

```bash
RSPIGOT_URL=http://127.0.0.1:25583 RSPIGOT_PLUGIN_NAME=hypolia-deacoudre cargo run --release -p hypolia-deacoudre
```

Le proxy Velocity se lance depuis [`hypolia/platform`](https://github.com/hypolia/platform).

## Construire les images

```bash
docker buildx bake
```

Optionnel : `ORCHESTRATOR_URL=http://127.0.0.1:8080` et `SERVER_ID=deacoudre-1` si l'orchestrateur local tourne. Sinon le plugin enchaîne les manches sur place.

En jeu : `/dac leave|hub|up|version`, `/rejouer`, et pour les admins (`deacoudre.admin`) `/dac forcestart|stop`.

Contrat du sidecar et variables d'environnement : [`docs/PLUGIN_CONTRACT.md`](./docs/PLUGIN_CONTRACT.md).

## Limites du SDK rspigot et contournements

| Manque | Contournement |
|---|---|
| `BlockFromTo` ne donne pas le monde | Annulé partout : un pod n'héberge qu'une arène. |
| Pas de filtre d'arène sur `EntityDamage` | Tous les dégâts des joueurs sont annulés : personne ne meurt dans ce jeu. |
| `RSPIGOT_PLUGIN_NAME` n'est pas lu par le SDK | Le nom vient de `CARGO_PKG_NAME` (`hypolia-deacoudre`). |
| Atterrir sur un bloc ne produit pas d'événement d'impact dédié | Un atterrissage hors de l'eau déclenche une chute, signalée par `EntityDamage` (cause `Fall`) puis annulée : c'est un raté. |

`PlayerBucketEmpty`, `PlayerBucketFill` et `FoodLevelChange` sont annulés mais pas couverts par le test d'intégration : le serveur de test ne sait pas mettre un seau dans la main d'un joueur.

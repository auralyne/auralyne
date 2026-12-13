# Auralyne Model Catalog — publication

Ce dossier contient le catalogue officiel généré depuis l'API Hugging Face
réelle (`tools/build_catalog.py` + `tools/split_catalog_families.py`).

> **Repo unique (0.1.30+)** : tout le catalogue est publié comme **UN SEUL
> asset** `model-catalog.zip` dans une release taguée `models` sur
> `auralyne/auralyne`. Le zip contient `catalog-release/` tel quel
> (index + catégories + media + `models/<cat>/*.json`) — plus aucun
> fichier n'est lu en raw sur le repo, et rien ne doit être commité au
> tag. Voir `release-content/PUBLISH.md` (canal « model catalog ») pour
> la procédure complète. La procédure ci-dessous est **obsolète**.

## Format attendu par l'app (historique — ne plus suivre)

- `catalog-index.json` → asset de la GitHub Release.
- `models/*.json` → autrefois lus en raw à `{tag}/catalog-release/models/*.json`.

Le client lit désormais tout depuis `model-catalog.zip` extrait dans le
cache (`src/`). Régénérer le zip après toute modification :

```bash
py -3 tools/pack_model_catalog.py   # catalog-release/ → release-content/models/model-catalog.zip
```

## Vérifier dans l'app

- Marketplace → « Synchroniser » ou sync auto au démarrage.
- Le statut catalogue (pied de sidebar) doit afficher « catalogue à jour »
  avec le numéro de version.

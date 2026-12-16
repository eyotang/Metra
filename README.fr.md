# Metra

[English](README.md) · [简体中文](README.zh-CN.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · **Français** · [Deutsch](README.de.md) · [Русский](README.ru.md)

## Présentation

**Votre utilisation des outils de code IA, en un coup d’œil.**

Suivez les quotas, les tokens et les coûts de Cursor, Codex, Claude Code et Antigravity CLI (`agy`) sur **macOS, Windows et Linux**.

- **Toujours à portée de vue.** Déplacez la bulle, ancrez-la au bord ou choisissez la barre d’état.
- **Vos outils au même endroit.** Consultez vos quotas restants, les heures de réinitialisation et votre consommation.
- **À votre façon.** Personnalisez l’ordre, les libellés, les couleurs et l’actualisation. Sept langues avec détection automatique.

L’interface utilise GPUI et GPUI Kit, sans moteur WebView.

| Détails d’utilisation | Paramètres d’affichage |
| :---: | :---: |
| <img src="docs/assets/readme/usage-demo.png" alt="Détails d’utilisation" width="320"> | <img src="docs/assets/readme/settings-demo.png" alt="Paramètres d’affichage" width="320"> |

Interface actuelle avec données simulées, sans informations de compte réelles. Les données disponibles dépendent du service et du mode de connexion.

## Premiers pas

**[Télécharger la dernière version](https://github.com/eyotang/Metra/releases/latest)**

| Système | Fichier | Installation |
| --- | --- | --- |
| macOS | `*-macos-universal.dmg` | Ouvrez le DMG et glissez Metra dans Applications. |
| Windows x64 | `*-windows-x64-setup.exe` | Lancez l’installateur ou utilisez l’EXE portable. |
| Linux x64 | `*-linux-x64.deb` | Installez avec `sudo apt install ./Metra-*-linux-x64.deb`. |

Sur macOS, après avoir déplacé l’application dans Applications, exécutez avant le premier lancement pour supprimer l’attribut de quarantaine :

```sh
sudo xattr -dr com.apple.quarantine /Applications/Metra.app
```

Lors du passage d’une version à signature ad hoc à une version signée avec Developer ID, le trousseau peut redemander une autorisation. Choisissez **Toujours autoriser** pour Metra afin que les versions suivantes signées par la même équipe conservent l’accès à cet élément.

Au démarrage, Metra recherche les outils installés. Dans les **Paramètres**, cliquez sur **Se connecter** à côté du nom de l’outil et suivez les instructions. Metra vérifie automatiquement la connexion. Après une installation, cliquez sur **Rechercher les outils**.

Le panneau d’utilisation affiche tous les outils auxquels vous êtes connecté. Metra ajoute chaque outil une seule fois et conserve sa position, son libellé et sa couleur après une déconnexion ou une désinstallation.

Dans **Paramètres → Affichage des services**, cochez les services à afficher dans la bulle et la barre d’état. Metra continue de détecter automatiquement les services décochés et de les afficher dans le panneau d’utilisation. Vos choix sont conservés après un redémarrage.

Cliquez sur la bulle pour consulter votre consommation. Pour obtenir les chiffres précis de Cursor, activez la **Compatibilité Cursor** dans les paramètres et autorisez la lecture des identifiants locaux.

Faites glisser la bulle pour la déplacer, y compris d’un écran à l’autre sous Windows. Par défaut, elle glisse vers le bord de l’écran où vous la relâchez et se replie. Si vous désactivez l’**ancrage automatique**, votre choix est conservé au redémarrage.

Réglez la langue, l’actualisation et le lancement au démarrage dans les paramètres. Fermer un panneau laisse Metra actif ; quittez via les paramètres ou le menu de la zone de notification.

Metra recherche les mises à jour au démarrage, puis une fois par jour tant qu’il est actif. Il récupère son manifeste de mise à jour sur Cloudflare à l’adresse `/metra/latest.json`. En cas d’échec, il récupère le même fichier sur GitHub Releases. Si les deux requêtes échouent, Metra réessaie après 5, puis 10, puis 20 minutes et respecte tout délai plus long demandé par le serveur. Si les trois tentatives échouent, la prochaine vérification automatique a lieu 24 heures plus tard.

Les vérifications en arrière-plan se limitent à signaler les nouvelles versions par un point sur la bulle, une entrée dans le menu de la zone de notification et un bandeau. Cliquez sur **Rechercher des mises à jour** dans le panneau d’utilisation pour télécharger aussitôt toute mise à jour disponible. La progression et la vitesse s’affichent au même endroit. Si Metra est à jour, un message s’affiche pendant six secondes en bas du panneau.

Après vérification de la signature, cliquez sur **Redémarrer** pour mettre à jour la version installée sous Windows x64. Sous macOS et Linux x64, choisissez **Ouvrir le paquet** pour ouvrir le DMG ou le DEB dans Téléchargements et terminer l’installation manuellement. Pour la version portable de Windows x64, **Afficher dans le dossier** permet de retrouver le nouvel EXE dans Téléchargements. Cliquez sur **Annuler** pour abandonner la mise à jour. Si aucun paquet signé compatible n’est disponible, Metra ouvre la page de la version sur GitHub.

[Configuration Linux](docs/linux.md) · [Widget Omarchy](integrations/omarchy/README.md)

## Développer et contribuer

Installez **Node.js 24+**, **Rust stable** et les outils ci-dessous. Créez un fork, clonez-le et exécutez à sa racine :

| Système | Outils |
| --- | --- |
| macOS | Outils en ligne de commande Xcode |
| Windows | Outils C++ Visual Studio, Windows SDK |
| Linux | Clang, CMake, pkg-config, Fontconfig, XKB, Wayland, Vulkan; X11/XWayland |

```sh
npm ci
npm run dev
```

Avant de soumettre une PR :

```sh
npm run check
npm test
npm run test:ui
```

Commencez dans `desktop-gpui/src/` pour l’interface, `src/providers/` pour les collecteurs et `src/service.rs` pour l’actualisation. `METRA_CONFIG_DIR` isole les paramètres de test.

Metra utilise `agy usage --json` pour consulter les quotas d’Antigravity. Pour choisir un exécutable `agy` particulier, indiquez son chemin complet dans `METRA_AGY_PATH`.

Gardez chaque PR ciblée : expliquez le problème, la modification et les vérifications. Ajoutez des captures pour les changements visuels et synchronisez les sept traductions et README concernés.

Sur macOS, Metra conserve le token Cursor importé dans sa propre entrée du trousseau système et en mémoire. Il le réimporte si le token local change ou si l’authentification échoue, et efface le cache à la déconnexion de Cursor ou à la désactivation du mode de compatibilité. La clé de déchiffrement de Cursor n’est pas copiée ; les identifiants ne figurent jamais dans les paramètres ni les journaux.

Les données Cursor utilisent en priorité la connexion CLI, avec repli sur l’application de bureau si elle est indisponible ou refusée. Sous Windows, Metra utilise le compte Windows actif pour déchiffrer le jeton de l’application de bureau. En cas d’échec du déchiffrement, Metra affiche l’erreur et conserve les dernières données d’utilisation récupérées.

Installation locale macOS : exécutez une fois `npm run setup:local-signing`, puis `npm run build` et `npm run install:local`. Réutilisez la même identité de signature lors des mises à jour pour lier l’accès au trousseau à Metra.

[Référence de compilation, distribution et collecte](docs/development.md) · [Issues](https://github.com/eyotang/Metra/issues) · [Pull requests](https://github.com/eyotang/Metra/pulls)

[Licence MIT.](LICENSE)

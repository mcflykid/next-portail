# Provenance de Rust 1.101.0 pour Linux musl

Ce dossier décrit les composants fournis pour la liaison sur `x86_64-unknown-linux-musl` et `aarch64-unknown-linux-musl`. Il sépare les avis du runtime des dépendances Cargo de l’application et des paquets du système. La présence d’un objet dans la chaîne de compilation ne prouve pas sa présence dans un exécutable. Cet inventaire technique ne formule aucune conclusion juridique.

- [rust-runtime.txt](rust-runtime.txt) réunit les avis. Il contient 112 textes distincts pour 271 références. Les textes d’origine restent dans leur langue et les doublons stricts partagent un bloc.
- [runtime.lock.json](runtime.lock.json) fixe les 44 URL publiques, les tailles, les SHA-256, les révisions et 38 fichiers par cible, dont 27 bibliothèques `.rlib` et 11 fichiers `self-contained`.
- [verify-runtime.py](verify-runtime.py) vérifie le verrou, le recueil et, sur demande, les sources et les relevés. Il n’installe ni n’exécute les composants recueillis.

## Chaîne de provenance

1. Le [canal Rust 1.101.0](https://static.rust-lang.org/dist/channel-rust-1.101.0.toml) du 24 décembre 2026 identifie la révision [4fe83d837](https://github.com/rust-lang/rust/tree/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25). Le verrou conserve le manifeste, sa somme, sa signature et les empreintes des archives `rust-std` et `rustc` des deux cibles et de l’archive commune `rust-src`.
2. Le [registre des images officielles](https://github.com/docker-library/official-images/blob/523b2ed362a99560af104a25d9b006e848c4ec69/library/rust) renvoie à la [recette alpine 3.25](https://github.com/rust-lang/docker-rust/blob/79d8ef656bee86cedacc426b8095dfe05b0e3696/stable/alpine/3.25/Dockerfile). Elle sélectionne rustup 1.29.4, le profil minimal et le triplet de chaque plateforme. Le digest de l’image dans le verrou est un repère de construction. La vérification des couches du registre relève d’un contrôle distinct.
3. Le [fichier COPYRIGHT](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/COPYRIGHT) de Rust indique Apache-2.0 ou MIT par défaut et renvoie à deux rapports de droits. Les membres `rustc/share/doc/rust/COPYRIGHT.html` et `COPYRIGHT-library.html` ont chacun la même empreinte sur les deux plateformes. Le recueil porte sur la bibliothèque standard. Le rapport de bibliothèque ne contient pas les rubriques exactes `addr2line 0.27.1` et `object 0.39.1`. Les versions et les avis sont donc recoupés avec [library/Cargo.lock](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/library/Cargo.lock) et les sources intégrées de `rust-src`.
4. Le lien Git [src/llvm-project](https://github.com/rust-lang/rust/tree/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/src) pointe vers [LLVM 23.1.8](https://github.com/rust-lang/llvm-project/tree/92e03afdfa564c44fe05fac9cc43180df9a9859d). Les [règles de construction](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/src/bootstrap/src/core/build_steps/llvm.rs#L2018-L2112) donnent l’origine des objets `crtbegin`, `crtend` et de `libunwind.a`. Le recueil comprend les textes [compiler-rt](https://github.com/rust-lang/llvm-project/blob/92e03afdfa564c44fe05fac9cc43180df9a9859d/compiler-rt/LICENSE.TXT) et [libunwind](https://github.com/rust-lang/llvm-project/blob/92e03afdfa564c44fe05fac9cc43180df9a9859d/libunwind/LICENSE.TXT), ainsi que le fichier de crédits livré avec compiler-rt. La mention historique de `CREDITS.TXT` dans le texte libunwind est conservée. Ce chemin n’était pas disponible à la racine de libunwind pour cette révision.
5. Les recettes [x86_64](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/src/ci/docker/host-x86_64/dist-x86_64-musl/Dockerfile) et [AArch64](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/src/ci/docker/host-x86_64/dist-arm-linux-musl/Dockerfile) emploient [musl-toolchain.sh](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/src/ci/docker/scripts/musl-toolchain.sh). Le [Makefile retenu](https://github.com/richfelker/musl-cross-make/blob/3635262e4524c991552789af6f36211a335a77b3/Makefile) fixe GCC 9.4.0 et musl 1.2.5. Le verrou inclut les deux correctifs 2025 de cette révision et les trois correctifs 2026 ajoutés par Rust. La chaîne `1.2.5` est aussi présente dans les deux archives `libc.a`. Les avis proviennent de [l’archive amont signée](https://musl.libc.org/releases.html) de musl 1.2.5. Le vérificateur ne recompile pas les sources corrigées.

## Quel runtime est sélectionné

Les cibles [x86_64](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/compiler/rustc_target/src/spec/targets/x86_64_unknown_linux_musl.rs) et [AArch64](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/compiler/rustc_target/src/spec/targets/aarch64_unknown_linux_musl.rs) fixent `crt_static_default = true`. La [base musl](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/compiler/rustc_target/src/spec/base/linux_musl.rs) et la [sélection de rustc](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/compiler/rustc_codegen_ssa/src/back/link.rs#L2364-L2405) font dépendre la liaison autonome de `crt-static` en l’absence de surcharge. Le `crt-static = false` de `builder-config` décrit la [construction de Rust lui-même](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/src/bootstrap/src/core/builder/cargo.rs#L1157-L1169). Le compilateur livré possède ses propres réglages pour les programmes qu’il construit.

En mode autonome, [Rust fournit](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/src/bootstrap/src/core/build_steps/compile.rs#L376-L433) la libc, les objets initiaux et finaux et libunwind. Le [type de sortie](https://github.com/rust-lang/rust/blob/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/compiler/rustc_target/src/spec/crt_objects.rs#L65-L85) détermine la variante effectivement choisie. Le paquet Rust `libc 0.2.191` déclare des interfaces. La bibliothèque C elle-même provient de musl.

La présence de `musl-dev`, GCC ou libgcc sur le constructeur ne tranche pas l’origine du code lié. Des drapeaux `-C link-self-contained=no` ou `-C target-feature=-crt-static`, des chemins de recherche ou une bibliothèque native additionnelle peuvent la modifier. Comparer les relevés de la construction, les entrées ELF et, si elle existe, la carte de liens. L’absence de `PT_INTERP` et de `DT_NEEDED` renseigne sur les dépendances dynamiques. Une carte de liens permet d’aller jusqu’aux membres d’archives retenus.

## Reconstruire et contrôler

Les commandes s’exécutent depuis ce dossier. Le vérificateur utilise Python 3.11 ou supérieur et sa bibliothèque standard. Python 3.13 convient. Les contrôles ordinaires restent hors ligne.

```sh
python3.13 -I verify-runtime.py
python3.13 -I test-runtime.py
```

Pour une première collecte, `--fetch` autorise explicitement le téléchargement des références manquantes avec curl, environ 309 Mo pour le cache complet. Chaque fichier passe par le contrôle de taille et d’empreinte. Une source déjà présente et différente arrête la vérification. La commande suivante écrit un fichier neuf et refuse l’écrasement.

```sh
python3.13 -I verify-runtime.py --cache cache --fetch --signatures --emit reconstruction.txt
cmp rust-runtime.txt reconstruction.txt
```

Pour tout rejouer hors ligne sur un cache complet, retirer `--fetch` et `--emit reconstruction.txt`. Avec `--signatures`, GnuPG et gpgv travaillent dans des dossiers éphémères avec les seules clés publiques du verrou. L’empreinte de la [clé Rust](https://static.rust-lang.org/rust-key.gpg.ascii) est `108F66205EAEB0AAA8DD5E1C85AB96E6FA1BE5FE`. Celle de la [clé musl](https://musl.libc.org/musl.pub) est `836489290BB6B70F99FFDA0556BCDB593020450F`. La signature historique musl utilise SHA-1. Chaque source est aussi verrouillée en SHA-256. Une politique de vérification incompatible doit être signalée.

Le rapprochement de `rust-src` couvre le manifeste des composants sélectionnés, les avis de leurs répertoires, les sommes des notices intégrées de 13 dépendances externes, les textes Unicode et LLVM et les mentions propres à certains fichiers. Les commentaires de licence sont extraits sans réécriture. La sélection conserve aussi des mentions de code de test ou d’autres variantes pour documenter leur origine.

## Sonde facultative sur le constructeur

Sur chaque architecture, utiliser le binaire rustc déjà installé dans la chaîne contrôlée. Conserver le relevé résultant dans un emplacement privé. Il peut inclure des chemins locaux.

```sh
set -eu
umask 077
td=$(rustc --print target-libdir)
(
  rustc -vV
  cfg=$(rustc --print cfg)
  printf '%s\n' "$cfg" | grep -E '^target_(arch|env|feature="crt-static")'
  sha256sum "$td"/self-contained/* "$td"/libstd-*.rlib "$td"/libcompiler_builtins-*.rlib "$td"/libunwind-*.rlib
) > evidence.txt
```

Comparer les deux fichiers conservés séparément. La vérification contrôle la bannière du compilateur, les versions, la révision, le triplet, le mode statique, le répertoire commun et les 14 empreintes par cible. Elle n’authentifie pas la machine ayant produit le relevé. Conservez l’identité de l’image et la commande de sonde avec les preuves de construction.

```sh
python3.13 -I verify-runtime.py --probe arm64/evidence.txt --probe amd64/evidence.txt
```

Une nouvelle version du compilateur, une autre cible ou une nouvelle provenance de la libc demande un nouveau rapprochement. Le SHA-256 du verrou figure dans le script pour détecter les modifications indépendantes. Cette liaison locale ne remplace pas la vérification des signatures amont.

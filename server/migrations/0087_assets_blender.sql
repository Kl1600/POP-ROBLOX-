-- #955 : un modèle de la galerie Blender de Forge, importé dans UEFN, est publié dans la bibliothèque publique.
-- description : mots-clés et mention « créé avec Blender dans POP Forge » (cherchés par search_library) ;
-- empreinte : SHA-256 du glTF, pour ne pas publier deux fois le même modèle.
ALTER TABLE assets ADD COLUMN description TEXT NOT NULL DEFAULT '';
ALTER TABLE assets ADD COLUMN empreinte TEXT;
CREATE UNIQUE INDEX IF NOT EXISTS assets_empreinte ON assets(empreinte) WHERE empreinte IS NOT NULL;

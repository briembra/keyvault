# 3D home screen

`vault3d.js` draws the safe as a 3D space. It only gets names and connections, never a secret.
The built file is `../ui/vault3d.js` and is committed, so `cargo build` needs no Node.

After a change:

    npm ci
    npm run build

Licences: three.js is MIT (`THREE-LICENSE.txt`), the B612 fonts are OFL (`../ui/fonts/LICENSE.txt`).

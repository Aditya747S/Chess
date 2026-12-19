<div align="center">
  <img width="115" height="115" src="src-tauri/icons/icon.png" alt="Chess">

  <h3 align="center">Chess</h3>

  <p align="center">A modern desktop chess workbench (GPL-3.0).</p>
</div>

Chess is a desktop chess workbench featuring a custom title bar, ribbon toolbar, docked clocks/notation/engine panels, and both Light and neutral Dark themes.

## Features

- Store and analyze your games from [lichess.org](https://lichess.org) and [chess.com](https://chess.com)
- Multi-engine analysis supporting UCI engines
- Prepare a repertoire and train it with spaced repetition
- Simple engine and database installation and management
- Create, manage, and search large game databases with filtering and fast position search
- Ribbon-based desktop shell with Home, Insert, Board, Training, Coach, Analysis, Engine, Library, Users, and View tabs

## Building from source

Refer to the [Tauri documentation](https://tauri.app/start/prerequisites/) for the requirements on your platform.

Chess uses pnpm as the package manager for dependencies. Refer to the [pnpm install instructions](https://pnpm.io/installation) for how to install it on your platform.

```bash
pnpm install
pnpm build
```

The built app can be found at `src-tauri/target/release`.

## License

Chess is licensed under GPL-3.0. Some bundled chess piece sets are distributed under separate licenses.

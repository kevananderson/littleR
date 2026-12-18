# littleR concept of operation

This document describes, step by step, how a software developer uses littleR to document the requirements of their software.

## Who it is for

You are a software developer. You want your software's requirements written down, kept next to the code, and checked as carefully as the code is. littleR keeps the requirements as plain YML files in your repository, so they are versioned, reviewed and merged together with the code they describe. People can read and edit them, and so can tools and AI agents.

## The idea in short

1. The requirements live in a `requirements` folder in your repository.
2. Every change to them goes through source control, like any other change.
3. `littler check` and `littler lint` find problems in them, on your computer and in continuous integration.
4. `littler edit` opens a user interface for reading and editing them.

## Step 1: Install littleR

Install littleR with your platform's package manager:

```sh
brew install littler      # macOS and Linux
choco install littler     # Windows
```

This installs one command, `littler`. On Windows, where commands are not case sensitive, `littleR` works too.

## Step 2: Set up your project

Open a terminal in the root of your repository and run:

```sh
littler
```

If the project has no `requirements` folder yet, littleR creates one:

```text
requirements/
├── config/
│   └── config.toml        settings: requirement types, code path, server port
├── requirements/
│   └── <type>.yml         one file per requirement type, such as service.yml
└── projects/
    └── p000001.yml        projects that arrange requirements into trees
```

- **Requirements** are stored by type. Each one has an r index, such as `r00000001`, and fields such as its title, the requirement itself, a description, assumptions, a component and labels.
- **Projects** select requirements and arrange them in a tree. The same requirement can be part of several projects.
- **The config** lists the requirement types you use. You can change them to suit your software.

Commit the new folder. From now on it is part of your project.

## Step 3: Bring in the requirements you already have

If your requirements are already written down somewhere else, import them:

```sh
littler import <source>
```

Each imported requirement gets a new r index. Indexes are never reused, even after a requirement is deleted, so an r index always means the same requirement throughout the history of the repository.

## Step 4: Write and organize requirements

You can change the requirements in whichever way suits the task:

- **The user interface.** Run `littler edit` from anywhere in the project. It starts the editor on your own computer and opens it in your browser. Only your computer can connect to it.
- **A text editor.** The files are readable YML, so a quick fix in your editor is fine.
- **An AI agent or a script.** The files are plain text with a simple, documented layout.

## Step 5: Check your work

Run either command from anywhere inside the project. littleR finds the `requirements` folder by looking in the current folder and then in each folder above it.

```sh
littler check    # prints whether the requirements pass; exits with 1 if they do not
littler lint     # prints every problem, then a summary
```

`littler lint` shows each problem the way the Rust compiler does: what is wrong, where (as `path:line:column`, which your editor turns into a link), the line itself, and an explanation:

```text
error: requirement r00000008 does not exist
  --> /home/me/project/requirements/projects/p000001.yml:12:3
   |
12 | - r00000008
   |   ^^^^^^^^^
   |
   = note: the item is dropped and those below it move up; ...
```

Errors mean that something could not be loaded. Warnings mean it was loaded but the file should be corrected. Both make `littler check` fail.

## Step 6: Commit through source control

The requirements are expected to be under source control. Commit requirement changes together with the code changes they belong to, and review them in the same pull request.

Source control is also your backup. The littleR editor writes its changes straight to the files, and your version history is what lets you review or undo them.

## Step 7: Check the requirements before every merge

Set up your continuous integration to run `littler check`, and require it to pass before a pull request can be merged. With GitHub Actions, add a workflow such as `.github/workflows/requirements.yml`:

```yaml
name: Requirements
on: [pull_request]

jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      # Install littleR here (see Step 1).
      - run: littler check
      # On failure, show what is wrong in the job's log.
      - if: failure()
        run: littler lint
```

Then make the check required in the repository's branch protection settings. A pull request with problems in its requirements can no longer be merged.

## Step 8: Edit in the user interface

```sh
littler edit
```

The editor saves every change to the files straight away, with no "are you sure" questions. This is safe because:

- the requirements are under source control, so every change can be reviewed and undone;
- edits made by hand or by other tools can always be checked with `littler check` and `littler lint`;
- the editor shows you any problems before you can change anything.

### The problems landing page

When littleR opens the files, it lints them. If it finds any problem, the editor opens on a landing page that lists every problem, just as `littler lint` prints it. Each place is a link that opens the file at that line in VS Code.

Saving rewrites a file from what littleR could read. Entries that were skipped because of errors, comments, and the file's layout are overwritten. The landing page explains this. Until you press the acknowledge button, every other page leads back to it and no edits are accepted.

You then have two choices:

- **Fix the problems first.** Follow the links, correct the files, and restart the editor. With no problems, it opens straight to the home page.
- **Acknowledge and continue.** The rest of the editor opens, and stays open until the editor stops. The problem list can still be seen at `/problems`.

## Everyday workflow

1. Create a branch for the change.
2. Change the code, and the requirements it affects, using `littler edit`, your editor, or an agent.
3. Run `littler lint` and fix what it finds.
4. Commit the code and the requirements together, and open a pull request.
5. Review the requirements changes in the PR. They are written as human readable yml files.
6. Continuous integration runs `littler check`. The pull request merges only when the code and the requirements both pass.

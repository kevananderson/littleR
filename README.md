# littleR

This project aims to allow software developers to include the software requirements as part of the project itself. The core ideas are as follows:

- Requirements are stored in a flat, text-based database. This lets agents access and help maintain the requirements.
- The requirements are stored in the same repository as the code. Like documentation, the requirements are part of the project.
- Version control of the requirements is integral with version control of the software.

This project can be used to track requirements for a product or a service, but it is built software first.

## Current Status

Currently this project is migrating from python to rust. The goal is to make a cleaner interface. The user should access the project via the user interface, but the agents can access the requirements directly.

## License

littleR is licensed under the [Apache License 2.0](LICENSE). The third-party work built into it, and the licenses that come with it, are listed in [NOTICE](NOTICE).

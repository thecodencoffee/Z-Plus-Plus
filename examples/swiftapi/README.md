# Hydrogen SwiftAPI catalog

From this generated project folder, check the entry point, run the HTTP tests and start the development server.

```sh
hydro check main.hydro
hydro test
hydro dev
```

Stop the server with Ctrl+C before running another example on the same port.

Use a SwiftAPI-enabled Hydrogen runtime. Run `hydro main.hydro` in a generated project
or `hydro examples/swiftapi/catalog.hydro` from the repository. Open
http://127.0.0.1:8000/docs and send GET /items/42. Expect id 42 and title
"Item 42". POST /items accepts {"name":"Desk","quantity":2} and echoes the
validated record. Missing quantity returns 422. No data is persisted.
Stop with Ctrl+C. The separate hello.hydro example serves GET / on the same port.

## Development commands

In a generated project, run `hydro dev` to watch Hydrogen files and rebuild.
Visit / for the rendered page. Adjust the Application record in main.hydro
to change the title, version or description. Set HYDRO_SWIFT_PORT to change
the port. Use `hydro test` for the tests.json HTTP checks and `hydro docs`
to print OpenAPI JSON. These commands start a native application.
Use `hydro export > index.html` for the standalone home page. Its API links
still require a running backend. Choose a new output file to avoid overwrites.

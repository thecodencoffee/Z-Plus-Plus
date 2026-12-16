# SwiftAPI catalog

Use a SwiftAPI-enabled Z++ runtime. Run `z++ main.z` in a generated project
or `z++ examples/swiftapi/catalog.z` from the repository. Open
http://127.0.0.1:8000/docs and send GET /items/42. Expect id 42 and title
"Item 42". POST /items accepts {"name":"Desk","quantity":2} and echoes the
validated record. Missing quantity returns 422. No data is persisted.
Stop with Ctrl+C. The separate hello.z example serves GET / on the same port.

## Development commands

In a generated project, run `z++ dev` to watch Z++ files and rebuild.
Visit / for the rendered page. Adjust the Application record in main.z
to change the title, version or description. Set ZPP_SWIFT_PORT to change
the port. Use `z++ test` for the tests.json HTTP checks and `z++ docs`
to print OpenAPI JSON. These commands start a native application.
Use `z++ export > index.html` for the standalone home page. Its API links
still require a running backend. Choose a new output file to avoid overwrites.

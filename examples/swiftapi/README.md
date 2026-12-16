# SwiftAPI catalog

Use a SwiftAPI-enabled Z++ runtime. Run `z++ main.z` in a generated project
or `z++ examples/swiftapi/catalog.z` from the repository. Open
http://127.0.0.1:8000/docs and send GET /items/42. Expect id 42 and title
"Item 42". POST /items accepts {"name":"Desk","quantity":2} and echoes the
validated record. Missing quantity returns 422. No data is persisted.
Stop with Ctrl+C. The separate hello.z example serves GET / on the same port.

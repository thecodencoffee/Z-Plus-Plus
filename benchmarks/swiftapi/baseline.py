"""External comparison server only. No Hydrogen program imports this module."""
import socket
import sys

import fastapi
import uvicorn

app = fastapi.FastAPI()


@app.get("/items/{id}")
async def item(id: int):
    return {"id": id, "title": f"Item {id}"}


if __name__ == "__main__":
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        print(f"http://127.0.0.1:{listener.getsockname()[1]}", file=sys.stderr, flush=True)
        uvicorn.Server(uvicorn.Config(app, access_log=False, log_level="warning",
                                      loop="asyncio", http="h11")).run(sockets=[listener])

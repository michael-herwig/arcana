"""Plain data carriers shared by the handler and the auth layer."""
from dataclasses import dataclass, field


@dataclass
class Request:
    method: str
    path: str
    headers: dict = field(default_factory=dict)
    params: dict = field(default_factory=dict)
    body: bytes = b""


@dataclass
class Response:
    status: int
    body: bytes = b""
    headers: dict = field(default_factory=dict)


@dataclass(frozen=True)
class Principal:
    name: str
    role: str = "user"

    @property
    def is_admin(self):
        return self.role == "admin"

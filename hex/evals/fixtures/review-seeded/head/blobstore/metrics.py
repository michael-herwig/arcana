"""Request counters in the Prometheus text format."""
import threading


def _escape(value):
    return str(value).replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n")


class Metrics:
    def __init__(self):
        self._lock = threading.Lock()
        self._counts = {}

    @staticmethod
    def _key(name, labels):
        return name, tuple(sorted((k, str(v)) for k, v in labels.items()))

    def inc(self, name, **labels):
        key = self._key(name, labels)
        with self._lock:
            self._counts[key] = self._counts.get(key, 0) + 1

    def get(self, name, **labels):
        with self._lock:
            return self._counts.get(self._key(name, labels), 0)

    def render(self):
        with self._lock:
            items = sorted(self._counts.items())
        lines = []
        for (name, labels), value in items:
            text = ",".join('%s="%s"' % (k, _escape(v)) for k, v in labels)
            lines.append("blobstore_%s%s %d" % (name, "{%s}" % text if text else "", value))
        return "\n".join(lines) + ("\n" if lines else "")

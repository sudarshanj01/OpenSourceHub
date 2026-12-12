"""Opt-in asyncio event stream helper for ZeroSIP (Voice AI / FastAPI / Pipecat friendly).

Usage:
    import asyncio, sip_python as sip
    from zerosip_async import iter_events

    async def main():
        ua = sip.UserAgent("0.0.0.0:0")
        async for event in iter_events(ua):
            if event["type"] == "IncomingCall":
                ua.answer(event["call_id"], None)
"""

import asyncio
from typing import Any, AsyncIterator, Dict, Optional


async def next_event(ua: Any, timeout_ms: int = 50) -> Optional[Dict[str, Any]]:
    """Non-blocking asyncio wrapper around `ua.poll_event(timeout_ms)`."""
    return await asyncio.to_thread(ua.poll_event, timeout_ms)


async def iter_events(ua: Any, timeout_ms: int = 50) -> AsyncIterator[Dict[str, Any]]:
    """Yield ZeroSIP events continuously without blocking the asyncio event loop."""
    while True:
        event = await next_event(ua, timeout_ms)
        if event is not None:
            yield event
        else:
            await asyncio.sleep(0)

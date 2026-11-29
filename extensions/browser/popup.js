const api = globalThis.browser ?? globalThis.chrome;

const description = document.querySelector("#description");
const status = document.querySelector("#status");
const submit = document.querySelector("#submit");
const nativeProbe = document.querySelector("#native-probe");

const NATIVE_HOST = "dev.kyrboforge.aoc_toolkit";
function parsePairingUrl(value) {
    const url = new URL(value);

    if (
        url.protocol !== "http:" ||
        url.hostname !== "127.0.0.1" ||
        url.pathname !== "/pair" ||
        url.username ||
        url.password ||
        url.search
    ) {
        return null;
    }

    const port = Number(url.port);
    const code = url.hash.slice(1);

    if (
        !Number.isInteger(port) ||
        port < 1 ||
        port > 65535 ||
        !/^[a-f0-9]{32}$/.test(code)
    ) {
        return null;
    }

    return { port, code };
}

async function initialize() {
    try {
        const [tab] = await api.tabs.query({
            active: true,
            currentWindow: true
        });

        const pairing = tab?.url
            ? parsePairingUrl(tab.url)
            : null;

        if (!pairing) {
            description.textContent =
                "No active AOC Toolkit pairing session.";

            return;
        }

        description.textContent =
            "AOC Toolkit pairing session detected.";

        submit.disabled = false;

        submit.addEventListener("click", async () => {
            submit.disabled = true;

            status.textContent = "Connecting...";

            try {
                const response = await fetch(
                    `http://127.0.0.1:${pairing.port}/probe`,
                    {
                        method: "POST",
                        headers: {
                            "X-Aoc-Pairing": pairing.code
                        },
                        credentials: "omit",
                        redirect: "error",
                        cache: "no-store",
                        signal: AbortSignal.timeout(5000)
                    }
                );

                if (response.status !== 204) {
                    throw new Error("Pairing rejected");
                }

                status.textContent =
                    "Successfully paired!";

                description.textContent =
                    "You can return to your terminal.";
            } catch {
                status.textContent =
                    "Pairing failed.";

                submit.disabled = false;
            }
        });
    } catch {
        description.textContent =
            "Cannot access the pairing page.";
    }
}
async function probeNativeConnection() {
    nativeProbe.disabled = true;

    status.textContent = "Testing native connection...";

    try {
        const response = await api.runtime.sendNativeMessage(
            NATIVE_HOST,
            { type: "ping" }
        );

        if (
            response?.type !== "pong" ||
            response?.protocol_version !== 1
        ) {
            throw new Error("Unexpected native host response");
        }

        status.textContent =
            "Native connection established. Protocol v1.";
    } catch (error) {
        status.textContent =
            `Native connection failed: ${error.message}`;
    } finally {
        nativeProbe.disabled = false;
    }
}

nativeProbe.addEventListener("click", probeNativeConnection);
initialize();
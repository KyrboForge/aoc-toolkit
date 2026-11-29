const form = document.querySelector("#pairing-form");
const portInput = document.querySelector("#port");
const codeInput = document.querySelector("#pairing-code");
const status = document.querySelector("#status");
const submit = document.querySelector("#submit");

form.addEventListener("submit", async (event) => {
    event.preventDefault();

    const port = Number(portInput.value);
    const code = codeInput.value.trim();

    if (
        !Number.isInteger(port) ||
        port < 1 ||
        port > 65535 ||
        !/^[a-f0-9]{32}$/.test(code)
    ) {
        status.textContent = "Invalid pairing details.";
        return;
    }

    submit.disabled = true;
    status.textContent = "Connecting...";

    try {
        const response = await fetch(
            `http://127.0.0.1:${port}/probe`,
            {
                method: "POST",
                headers: {
                    "X-Aoc-Pairing": code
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

        status.textContent = "Successfully paired!";
        codeInput.value = "";
    } catch {
        status.textContent =
            "Pairing failed. Check the CLI and try again.";
    } finally {
        submit.disabled = false;
    }
});
/**
 * Copies text to the clipboard.
 *
 * `navigator.clipboard` only exists in secure contexts (HTTPS or localhost).
 * The panel is also opened over plain HTTP on a LAN address, where copying
 * from a selected text field still works.
 */
export async function copyText(text: string): Promise<boolean> {
    if (navigator.clipboard?.writeText) {
        try {
            await navigator.clipboard.writeText(text)

            return true
        } catch {
            // Fall through to the selection-based copy.
        }
    }

    const field = document.createElement('textarea')

    field.value = text
    field.setAttribute('readonly', '')
    field.style.position = 'fixed'
    field.style.opacity = '0'
    document.body.appendChild(field)
    field.select()

    try {
        return document.execCommand('copy')
    } catch {
        return false
    } finally {
        field.remove()
    }
}

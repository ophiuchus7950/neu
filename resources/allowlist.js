// Allowlist page JavaScript
// Handles domain allowlist management

(function() {
    'use strict';

    // State
    let domains = [];

    let allowlistEl = null;
    let domainInput = null;

    // Initialize on DOM ready
    document.addEventListener('DOMContentLoaded', () => {
        allowlistEl = document.getElementById('allowlist');
        domainInput = document.getElementById('domainInput');
        loadAllowlist();

        // Enter key to submit
        if (domainInput) {
            domainInput.addEventListener('keypress', (e) => {
                if (e.key === 'Enter') addDomain();
            });
        }
    });

    // Load the allowlist from the adblock engine
    async function loadAllowlist() {
        try {
            if (window.neu && window.neu.adblock) {
                const list = await window.neu.adblock.getAllowlist();
                domains = (Array.isArray(list) ? list : []).map(d => ({ domain: d }));
            }
        } catch (e) {
            console.warn('Failed to load allowlist:', e);
        }
        renderAllowlist();
    }

    function renderAllowlist() {
        if (!allowlistEl) return;

        if (domains.length === 0) {
            allowlistEl.innerHTML = `
                <div class="empty-state">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" style="width: 64px; height: 64px; margin-bottom: 16px; opacity: 0.5;">
                        <circle cx="12" cy="12" r="10"/>
                        <path d="M12 6v6l4 2"/>
                    </svg>
                    <p>No sites in allowlist</p>
                    <p style="font-size: 0.9rem; margin-top: 8px;">Add a domain to disable adblocking for that site</p>
                </div>
            `;
            return;
        }

        allowlistEl.innerHTML = domains.map(d => `
            <div class="allowlist-item">
                <div class="allowlist-info">
                    <div class="allowlist-icon">🌐</div>
                    <span class="allowlist-domain">${escapeHtml(d.domain)}</span>
                </div>
                <div class="allowlist-actions">
                    <button class="icon-btn" title="Remove" data-domain="${escapeHtml(d.domain)}">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                            <line x1="18" y1="6" x2="6" y2="18"/>
                            <line x1="6" y1="6" x2="18" y2="18"/>
                        </svg>
                    </button>
                </div>
            </div>
        `).join('');

        // Remove buttons (data-domain + delegation, no inline string handlers)
        allowlistEl.querySelectorAll('button[data-domain]').forEach(button => {
            button.addEventListener('click', () => removeDomain(button.dataset.domain));
        });
    }

    function escapeHtml(text) {
        const div = document.createElement('div');
        div.textContent = text;
        return div.innerHTML;
    }

    async function addDomain() {
        const domain = domainInput?.value?.trim()?.toLowerCase() || '';
        if (!domain) return;

        // Validate domain format
        const domainRegex = /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)+$/;
        if (!domainRegex.test(domain) && domain !== 'localhost') {
            alert('Please enter a valid domain (e.g., example.com)');
            return;
        }

        if (domains.some(d => d.domain === domain)) {
            alert('Domain already in allowlist');
            return;
        }

        try {
            // Send to adblock engine
            if (window.neu && window.neu.adblock) {
                await window.neu.adblock.addAllowlist(domain);
            }
            domains.push({ domain });
            if (domainInput) domainInput.value = '';
            renderAllowlist();
        } catch (e) {
            console.warn('Failed to add domain:', domain, e);
        }
    }

    async function removeDomain(domain) {
        if (confirm(`Remove ${domain} from allowlist?`)) {
            try {
                if (window.neu && window.neu.adblock) {
                    await window.neu.adblock.removeAllowlist(domain);
                }
                domains = domains.filter(d => d.domain !== domain);
                renderAllowlist();
            } catch (e) {
                console.warn('Failed to remove domain:', domain, e);
            }
        }
    }

    // Expose for debugging
    window.addDomain = addDomain;
    window.removeDomain = removeDomain;
})();

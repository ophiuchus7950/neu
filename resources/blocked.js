// Blocked page JavaScript
// Handles allow once, allow domain, and go back actions

(function() {
    'use strict';

    // State
    let blockedUrl = '';

    // Initialize on DOM ready
    document.addEventListener('DOMContentLoaded', () => {
        initUrl();
    });

    function initUrl() {
        const urlParams = new URLSearchParams(window.location.search);
        blockedUrl = urlParams.get('url') || '';

        const displayUrl = decodeURIComponent(blockedUrl);
        const displayEl = document.getElementById('blockedUrlDisplay');
        const codeEl = document.getElementById('blockedUrlCode');

        if (displayEl) {
            try {
                displayEl.textContent = new URL(displayUrl).hostname;
            } catch {
                displayEl.textContent = 'unknown';
            }
        }

        if (codeEl) {
            codeEl.textContent = displayUrl;
        }
    }

    async function allowOnce() {
        console.log('Allow once:', blockedUrl);
        try {
            if (window.neu && window.neu.tab) {
                await window.neu.tab.navigate(blockedUrl);
            } else {
                window.location.href = blockedUrl;
            }
        } catch (e) {
            console.warn('Failed to allow once:', e);
        }
    }

    async function allowDomain() {
        try {
            const domain = new URL(blockedUrl).hostname;
            console.log('Allow domain:', domain);

            if (window.neu && window.neu.adblock) {
                await window.neu.adblock.addAllowlist(domain);
            }

            // Then navigate
            await allowOnce();
        } catch (e) {
            console.warn('Failed to allow domain:', e);
        }
    }

    function goBack() {
        if (window.history.length > 1) {
            window.history.back();
        } else {
            window.close();
        }
    }

    // Expose for debugging
    window.__NEU_BLOCKED__ = {
        allowOnce,
        allowDomain,
        goBack,
    };

})();
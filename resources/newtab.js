// New Tab page JavaScript
// Handles search, shortcuts, and shields status

(function() {
    'use strict';

    // Initialize on DOM ready
    document.addEventListener('DOMContentLoaded', () => {
        initSearch();
        initShortcuts();
        initShields();
    });

    function initSearch() {
        const searchInput = document.getElementById('searchInput');
        if (!searchInput) return;

        // Focus on load
        searchInput.focus();

        // Handle search submission
        searchInput.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') {
                const query = searchInput.value.trim();
                if (query) {
                    navigate(query);
                }
            }
        });

        // Also handle paste
        searchInput.addEventListener('paste', () => {
            setTimeout(() => {
                const query = searchInput.value.trim();
                if (query && query.includes('\n')) {
                    navigate(query.replace(/\n/g, ''));
                }
            }, 0);
        });
    }

    function initShortcuts() {
        // Shortcuts are rendered server-side
        // Could add drag-and-drop reordering here
    }

    function initShields() {
        // Update shields status periodically
        updateShieldsStatus();
        setInterval(updateShieldsStatus, 30000);
    }

    async function updateShieldsStatus() {
        try {
            if (window.neu && window.neu.adblock) {
                const stats = await window.neu.adblock.getStats();
                const shieldsStatus = document.getElementById('shieldsStatus');
                if (shieldsStatus) {
                    shieldsStatus.textContent = stats.enabled
                        ? `Shields Up • ${(stats.requestsBlocked || 0).toLocaleString()} blocked`
                        : 'Shields Down';
                }
            }
        } catch (e) {
            console.warn('Failed to update shields status:', e);
        }
    }

    function navigate(query) {
        // Check if it's a URL
        if (isValidUrl(query)) {
            if (window.neu && window.neu.tab) {
                window.neu.tab.navigate(query);
            } else {
                window.location.href = query;
            }
        } else {
            // Use default search engine
            const searchUrl = 'https://search.brave.com/search?q=' + encodeURIComponent(query);
            if (window.neu && window.neu.tab) {
                window.neu.tab.navigate(searchUrl);
            } else {
                window.location.href = searchUrl;
            }
        }
    }

    function isValidUrl(string) {
        try {
            const url = new URL(string);
            return url.protocol === 'http:' || url.protocol === 'https:';
        } catch (_) {
            return false;
        }
    }

    // Expose for debugging
    window.__NEU_NEWTAB__ = { navigate, isValidUrl };

})();
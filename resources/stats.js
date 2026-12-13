// Stats page JavaScript
// Handles statistics visualization

(function() {
    'use strict';

    // Chart drawing functions
    function drawBarChart(canvasId, data, labels, maxVal, color) {
        const canvas = document.getElementById(canvasId);
        if (!canvas) return;
        const ctx = canvas.getContext('2d');
        const dpr = window.devicePixelRatio || 1;
        canvas.width = canvas.offsetWidth * dpr;
        canvas.height = canvas.offsetHeight * dpr;
        ctx.scale(dpr, dpr);

        const width = canvas.offsetWidth;
        const height = canvas.offsetHeight;
        const padding = 40;
        const chartWidth = width - padding * 2;
        const chartHeight = height - padding * 2;

        ctx.clearRect(0, 0, width, height);

        // Draw axes
        ctx.strokeStyle = '#2a2a4a';
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(padding, padding);
        ctx.lineTo(padding, height - padding);
        ctx.lineTo(width - padding, height - padding);
        ctx.stroke();

        // Draw bars
        const barWidth = chartWidth / data.length * 0.8;
        const barGap = chartWidth / data.length * 0.2;
        const maxData = Math.max(...data, 1);

        data.forEach((value, i) => {
            const x = padding + i * (barWidth + barGap) + barGap / 2;
            const barHeight = (value / maxData) * chartHeight;
            const y = height - padding - barHeight;

            ctx.fillStyle = color;
            ctx.fillRect(x, y, barWidth, barHeight);

            // Label
            ctx.fillStyle = '#a0a0a0';
            ctx.font = '10px sans-serif';
            ctx.textAlign = 'center';
            ctx.fillText(labels[i], x + barWidth / 2, height - padding + 18);
        });

        // Y-axis labels
        ctx.fillStyle = '#6a6a6a';
        ctx.font = '10px sans-serif';
        ctx.textAlign = 'right';
        for (let i = 0; i <= 4; i++) {
            const val = Math.round((maxData / 4) * (4 - i));
            const y = padding + i * (chartHeight / 4);
            ctx.fillText(val.toLocaleString(), padding - 8, y + 3);
        }
    }

    function drawPieChart(canvasId, data, labels, colors) {
        const canvas = document.getElementById(canvasId);
        if (!canvas) return;
        const ctx = canvas.getContext('2d');
        const dpr = window.devicePixelRatio || 1;
        canvas.width = canvas.offsetWidth * dpr;
        canvas.height = canvas.offsetHeight * dpr;
        ctx.scale(dpr, dpr);

        const width = canvas.offsetWidth;
        const height = canvas.offsetHeight;
        const centerX = width / 2;
        const centerY = height / 2;
        const radius = Math.min(width, height) / 2 - 60;

        const total = data.reduce((a, b) => a + b, 0);
        let startAngle = -Math.PI / 2;

        data.forEach((value, i) => {
            const sliceAngle = (value / total) * 2 * Math.PI;
            ctx.beginPath();
            ctx.moveTo(centerX, centerY);
            ctx.arc(centerX, centerY, radius, startAngle, startAngle + sliceAngle);
            ctx.closePath();
            ctx.fillStyle = colors[i];
            ctx.fill();
            startAngle += sliceAngle;
        });

        // Legend
        const legendX = centerX + radius + 20;
        let legendY = centerY - (labels.length * 20) / 2;
        ctx.font = '12px sans-serif';
        ctx.textAlign = 'left';
        labels.forEach((label, i) => {
            ctx.fillStyle = colors[i];
            ctx.fillRect(legendX, legendY, 12, 12);
            ctx.fillStyle = '#e8e8e8';
            ctx.fillText(label, legendX + 18, legendY + 9);
            legendY += 22;
        });
    }

    // Initialize on DOM ready
    document.addEventListener('DOMContentLoaded', () => {
        initCharts();
        initTimeRange();
        loadStats();
        setInterval(loadStats, 10000);
    });

    function initCharts() {
        // Mock data
        const hourlyData = [12, 19, 8, 25, 32, 18, 45, 38, 52, 61, 47, 39, 55, 68, 72, 59, 44, 38, 31, 28, 22, 18, 15, 12];
        const hourlyLabels = Array.from({length: 24}, (_, i) => `${i}:00`);
        const typesData = [450, 320, 180, 95];
        const typesLabels = ['Network', 'Cosmetic', 'Scriptlets', 'Redirects'];
        const typesColors = ['#1a73e8', '#22a022', '#c89600', '#dc3232'];

        drawBarChart('blockedChart', hourlyData, hourlyLabels, Math.max(...hourlyData), '#1a73e8');
        drawPieChart('typesChart', typesData, ['Network', 'Cosmetic', 'Scriptlets', 'Redirects'], ['#1a73e8', '#22a022', '#c89600', '#dc3232']);
    }

    function initTimeRange() {
        document.querySelectorAll('.time-btn').forEach(btn => {
            btn.addEventListener('click', () => {
                document.querySelectorAll('.time-btn').forEach(b => b.classList.remove('active'));
                btn.classList.add('active');
            });
        });
    }

    async function loadStats() {
        try {
            if (window.neu && window.neu.adblock) {
                const stats = await window.neu.adblock.getStats();
                updateStats(stats);
            }
        } catch (e) {
            console.warn('Failed to load stats:', e);
        }
    }

    function updateStats(stats) {
        const blocked = stats.requestsBlocked || 0;
        const checked = stats.checked || 0;
        const statBlocked = document.getElementById('statBlocked');
        const statAllowed = document.getElementById('statAllowed');
        const statCosmetic = document.getElementById('statCosmetic');
        const statScriptlets = document.getElementById('statScriptlets');
        const statRedirects = document.getElementById('statRedirects');
        const statFilters = document.getElementById('statFilters');
        const statBlockRate = document.getElementById('statBlockRate');

        if (statBlocked) statBlocked.textContent = blocked.toLocaleString();
        if (statAllowed) statAllowed.textContent = Math.max(0, checked - blocked).toLocaleString();
        if (statCosmetic) statCosmetic.textContent = (stats.selectorsInjected || 0).toLocaleString();
        if (statScriptlets) statScriptlets.textContent = (stats.scriptletsInjected || 0).toLocaleString();
        if (statRedirects) statRedirects.textContent = (stats.redirectRulesMatched || 0).toLocaleString();
        if (statFilters) statFilters.textContent = '--';

        const rate = checked > 0 ? ((blocked / checked) * 100).toFixed(1) : 0;
        if (statBlockRate) statBlockRate.textContent = rate + '%';

        // Mock tables
        renderTopDomains();
        renderFilterLists();
    }

    function renderTopDomains() {
        const topDomains = [
            { domain: 'googleads.g.doubleclick.net', blocked: 1245, allowed: 23, rate: 98.2 },
            { domain: 'pagead2.googlesyndication.com', blocked: 987, allowed: 12, rate: 98.8 },
            { domain: 'analytics.google.com', blocked: 654, allowed: 45, rate: 93.6 },
            { domain: 'connect.facebook.net', blocked: 432, allowed: 8, rate: 98.2 },
            { domain: 'ads.twitter.com', blocked: 321, allowed: 5, rate: 98.5 },
            { domain: 'cdn.adsafeprotected.com', blocked: 210, allowed: 0, rate: 100 },
            { domain: 'pixel.quantserve.com', blocked: 189, allowed: 2, rate: 98.9 },
            { domain: 'sync.adobe.com', blocked: 156, allowed: 1, rate: 99.4 },
        ];

        const body = document.getElementById('topDomainsBody');
        if (!body) return;

        body.innerHTML = topDomains.map(d => `
            <tr>
                <td><span class="domain-name">${d.domain}</span></td>
                <td>${d.blocked.toLocaleString()}</td>
                <td>${d.allowed.toLocaleString()}</td>
                <td><span class="block-rate ${d.rate > 95 ? 'high' : d.rate > 90 ? 'medium' : 'low'}">${d.rate}%</span></td>
            </tr>
        `).join('');
    }

    function renderFilterLists() {
        const filterLists = [
            { name: 'EasyList', rules: 75000, matched: 23450, last: '2 min ago' },
            { name: 'EasyPrivacy', rules: 15000, matched: 8920, last: '5 min ago' },
            { name: 'uBlock Filters', rules: 50000, matched: 18750, last: '1 min ago' },
            { name: 'Brave Filters', rules: 15000, matched: 12300, last: '30 sec ago' },
            { name: 'uBlock Badware', rules: 5000, matched: 120, last: '1 hour ago' },
            { name: 'uBlock Annoyances', rules: 8000, matched: 3400, last: '2 hours ago' },
        ];

        const body = document.getElementById('filterListBody');
        if (!body) return;

        body.innerHTML = filterLists.map(f => `
            <tr>
                <td>${f.name}</td>
                <td>${f.rules.toLocaleString()}</td>
                <td>${f.matched.toLocaleString()}</td>
                <td>${f.last}</td>
            </tr>
        `).join('');
    }

    // Handle window resize
    let resizeTimeout;
    window.addEventListener('resize', () => {
        clearTimeout(resizeTimeout);
        resizeTimeout = setTimeout(() => {
            const hourlyData = [12, 19, 8, 25, 32, 18, 45, 38, 52, 61, 47, 39, 55, 68, 72, 59, 44, 38, 31, 28, 22, 18, 15, 12];
            const hourlyLabels = Array.from({length: 24}, (_, i) => `${i}:00`);
            const typesData = [450, 320, 180, 95];
            const typesLabels = ['Network', 'Cosmetic', 'Scriptlets', 'Redirects'];
            const typesColors = ['#1a73e8', '#22a022', '#c89600', '#dc3232'];

            drawBarChart('blockedChart', hourlyData, hourlyLabels, Math.max(...hourlyData), '#1a73e8');
            drawPieChart('typesChart', typesData, ['Network', 'Cosmetic', 'Scriptlets', 'Redirects'], ['#1a73e8', '#22a022', '#c89600', '#dc3232']);
        }, 100);
    });
})();
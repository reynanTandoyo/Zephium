(function (token, label) {
  'use strict';
  var ATTRIBUTE = 'data-zephium-video-save';
  var SIZE = 32;
  var MARGIN = 8;
  var HIDE_DELAY_MS = 2000;
  if (top !== self) {
    return Promise.resolve('');
  }
  var stale = document.querySelectorAll('[' + ATTRIBUTE + ']');
  for (var index = 0; index < stale.length; index += 1) {
    stale[index].remove();
  }
  return new Promise(function (resolve) {
    var host = document.createElement('div');
    host.setAttribute(ATTRIBUTE, token);
    var hostStyle = host.style;
    hostStyle.setProperty('position', 'fixed', 'important');
    hostStyle.setProperty('z-index', '2147483647', 'important');
    hostStyle.setProperty('width', SIZE + 'px', 'important');
    hostStyle.setProperty('height', SIZE + 'px', 'important');
    hostStyle.setProperty('margin', '0', 'important');
    hostStyle.setProperty('padding', '0', 'important');
    hostStyle.setProperty('border', '0', 'important');
    hostStyle.setProperty('display', 'none', 'important');
    var root = host.attachShadow({ mode: 'closed' });
    var button = document.createElement('button');
    button.setAttribute('type', 'button');
    button.setAttribute('aria-label', label);
    button.setAttribute('title', label);
    var buttonStyle = button.style;
    buttonStyle.setProperty('box-sizing', 'border-box');
    buttonStyle.setProperty('width', SIZE + 'px');
    buttonStyle.setProperty('height', SIZE + 'px');
    buttonStyle.setProperty('margin', '0');
    buttonStyle.setProperty('padding', '0');
    buttonStyle.setProperty('border', '0');
    buttonStyle.setProperty('border-radius', '50%');
    buttonStyle.setProperty('background', 'rgba(24, 24, 27, 0.78)');
    buttonStyle.setProperty('box-shadow', '0 1px 4px rgba(0, 0, 0, 0.45)');
    buttonStyle.setProperty('cursor', 'pointer');
    buttonStyle.setProperty('display', 'flex');
    buttonStyle.setProperty('align-items', 'center');
    buttonStyle.setProperty('justify-content', 'center');
    var svgNamespace = 'http://www.w3.org/2000/svg';
    var icon = document.createElementNS(svgNamespace, 'svg');
    icon.setAttribute('width', '16');
    icon.setAttribute('height', '16');
    icon.setAttribute('viewBox', '0 0 16 16');
    icon.setAttribute('aria-hidden', 'true');
    var arrow = document.createElementNS(svgNamespace, 'path');
    arrow.setAttribute('d', 'M8 2.5v7.5M4.75 7 8 10.25 11.25 7M3 13h10');
    arrow.setAttribute('fill', 'none');
    arrow.setAttribute('stroke', '#ffffff');
    arrow.setAttribute('stroke-width', '1.6');
    arrow.setAttribute('stroke-linecap', 'round');
    arrow.setAttribute('stroke-linejoin', 'round');
    icon.appendChild(arrow);
    button.appendChild(icon);
    root.appendChild(button);

    var current = null;
    var hideTimer = 0;
    var done = false;

    function qualifies(video) {
      var source = video.currentSrc;
      return (
        typeof source === 'string' &&
        source.indexOf('https:') === 0 &&
        !video.srcObject &&
        (video.mediaKeys === null || video.mediaKeys === undefined) &&
        isFinite(video.duration) &&
        video.duration > 0 &&
        video.readyState >= 1
      );
    }

    function place(video) {
      var rect = video.getBoundingClientRect();
      if (rect.width < 2 * SIZE || rect.height < 2 * SIZE) {
        return false;
      }
      var left = Math.min(rect.right, innerWidth) - SIZE - MARGIN;
      var topEdge = Math.max(rect.top, 0) + MARGIN;
      hostStyle.setProperty('left', Math.max(left, 0) + 'px', 'important');
      hostStyle.setProperty('top', Math.max(topEdge, 0) + 'px', 'important');
      return true;
    }

    function hide() {
      hideTimer = 0;
      current = null;
      hostStyle.setProperty('display', 'none', 'important');
    }

    function cancelHide() {
      if (hideTimer) {
        clearTimeout(hideTimer);
        hideTimer = 0;
      }
    }

    function scheduleHide() {
      if (current && !hideTimer) {
        hideTimer = setTimeout(hide, HIDE_DELAY_MS);
      }
    }

    function videoIn(event) {
      var path = typeof event.composedPath === 'function' ? event.composedPath() : [event.target];
      for (var step = 0; step < path.length; step += 1) {
        if (path[step] instanceof HTMLVideoElement) {
          return path[step];
        }
      }
      return null;
    }

    function onOver(event) {
      if (done) {
        return;
      }
      if (event.target === host) {
        cancelHide();
        return;
      }
      var video = videoIn(event);
      if (video && qualifies(video) && place(video)) {
        cancelHide();
        current = video;
        if (!host.isConnected) {
          (document.body || document.documentElement).appendChild(host);
        }
        hostStyle.setProperty('display', 'block', 'important');
        return;
      }
      scheduleHide();
    }

    function onMove() {
      if (current && !done) {
        if (!place(current)) {
          hide();
        }
      }
    }

    function finish(answer) {
      if (done) {
        return;
      }
      done = true;
      cancelHide();
      removeEventListener('mouseover', onOver, true);
      removeEventListener('scroll', onMove, true);
      removeEventListener('resize', onMove, true);
      removeEventListener('pagehide', onHide, true);
      host.remove();
      resolve(answer);
    }

    function onHide() {
      finish('');
    }

    button.addEventListener('click', function (event) {
      if (!event.isTrusted) {
        return;
      }
      var video = current;
      if (!video) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      var source = String(video.currentSrc);
      finish(
        JSON.stringify({
          u: source,
          m: source.indexOf('blob:') === 0,
          e: video.mediaKeys !== null && video.mediaKeys !== undefined,
        })
      );
    });

    addEventListener('mouseover', onOver, { capture: true, passive: true });
    addEventListener('scroll', onMove, { capture: true, passive: true });
    addEventListener('resize', onMove, { capture: true, passive: true });
    addEventListener('pagehide', onHide, { capture: true });
  });
})

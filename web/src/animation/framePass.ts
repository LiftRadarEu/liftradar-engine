// A frame's one render pass. By default everything that draws over a frame does so in a pass of its own, which
// loads the whole multisampled picture and stores it again: nothing on a computer, most of a frame on a phone, whose
// GPU keeps the picture in tiles. Between beginFrame and endFrame they all draw in the same one instead.

type Open = { color: GPUTextureView; encoder: GPUCommandEncoder; pass: GPURenderPassEncoder };
const open = new WeakMap<GPUDevice, Open>();

/** Opens the frame's pass on `color` and `depth`, cleared; what it draws ends up in `resolve`, and only there. */
export function beginFrame(device: GPUDevice, color: GPUTextureView, depth: GPUTextureView, resolve: GPUTextureView, clear: GPUColor) {
  const encoder = device.createCommandEncoder();
  const pass = encoder.beginRenderPass({
    colorAttachments: [{ view: color, resolveTarget: resolve, clearValue: clear, loadOp: 'clear', storeOp: 'discard' }],
    depthStencilAttachment: { view: depth, depthClearValue: 1, depthLoadOp: 'clear', depthStoreOp: 'discard' },
  });
  open.set(device, { color, encoder, pass });
}

export function endFrame(device: GPUDevice) {
  const frame = open.get(device);
  if (!frame) return;
  open.delete(device);
  frame.pass.end();
  device.queue.submit([frame.encoder.finish()]);
}

/** Draws over the frame: in its open pass, or in one of its own; with `clear`, over nothing. */
export function overFrame(
  device: GPUDevice,
  color: GPUTextureView,
  depth: GPUTextureView,
  draw: (pass: GPURenderPassEncoder) => void,
  clear?: GPUColor,
) {
  const frame = open.get(device);
  if (frame?.color === color) {
    draw(frame.pass);
    return;
  }
  const encoder = device.createCommandEncoder();
  const loadOp = clear ? 'clear' : 'load';
  const pass = encoder.beginRenderPass({
    colorAttachments: [{ view: color, ...(clear ? { clearValue: clear } : {}), loadOp, storeOp: 'store' }],
    depthStencilAttachment: { view: depth, ...(clear ? { depthClearValue: 1 } : {}), depthLoadOp: loadOp, depthStoreOp: 'store' },
  });
  draw(pass);
  pass.end();
  device.queue.submit([encoder.finish()]);
}

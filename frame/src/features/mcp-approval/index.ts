// All of it loads only once an app asks: the browser starts without it.
export const loadApprovalNotice = () => import("./components/ApprovalNotice.svelte");
/** The sign, once the notice is here too: where the notice shows, the sign never flashes first. */
export const loadApprovalWaiting = async () => {
  const [sign] = await Promise.all([
    import("./components/ApprovalWaiting.svelte"),
    loadApprovalNotice(),
  ]);
  return sign;
};
export const loadApprovalCard = () => import("./components/ApprovalCard.svelte");

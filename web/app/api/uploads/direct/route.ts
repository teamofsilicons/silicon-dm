/**
 * A large file the browser sends to Silicon Briefcase's storage itself, in parts (lib/upload/client.ts sendDirect), so
 * its bytes never pass through this website. This server only does what needs DM's proof, one short request each, and
 * keeps nothing in between; `operation` is a UUID the page made for this upload and repeats in every request:
 *
 *   POST   ?operation&name&size&sha256   reserves it (Content-Type: the file's, no body):
 *          200 {"type":"upload.direct","data":{"upload_id","capability","parts_url","stored_name","name","content_type"}}
 *   PUT    ?operation&upload&name        every byte is there (`upload` and `name`: the upload_id and stored_name above):
 *          publishes it, 200 {"type":"upload","data":{"url"}}; asked again, it answers the same
 *   DELETE ?operation                    cancels it, 200 {"type":"upload.cancel","data":{"state":"cancelled"|"stopped"}}
 *          ("stopped": Briefcase did not let go of the reservation, which expires there within a day)
 *
 * The capability goes to the browser on purpose: it can send exactly the reserved bytes and do nothing else, and
 * Briefcase picks the storage host nearest to whoever asks for the parts. 409 direct_upload_unavailable without
 * BRIEFCASE_STORAGE_ORIGINS (the pages' security policy would refuse the storage's hosts): the page then sends the file
 * through POST /api/uploads. Who may call it, and the errors, are that route's.
 */
import type { NextRequest, NextResponse } from "next/server";
import { cancelReservation, cleanFileName, contentTypeFor, declaredManifest, failureOf, finishDirect, reserveDirect, storedName, UploadFailure, UploadProof, type EnabledUploads } from "@/lib/server/briefcase";
import { json } from "@/lib/server/responses";
import { failed, uploadCaller } from "@/lib/server/upload-identity";

export const dynamic = "force-dynamic";

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

interface Step {
  settings: EnabledUploads;
  proof: UploadProof;
  query: URLSearchParams;
  operation: string;
  owner: string;
  appId: string;
}

/** One step for the signed-in Carbon, with a proof that ends with it. */
async function step(request: NextRequest, work: (step: Step) => Promise<{ type: string; data: unknown }>): Promise<NextResponse> {
  const caller = await uploadCaller(request);
  if (caller instanceof Response) return caller;
  const { env, settings, session } = caller;
  let proof: UploadProof | null = null;
  try {
    const query = request.nextUrl.searchParams;
    const operation = uuidIn(query, "operation");
    if (!settings.storage.length) throw new UploadFailure(409, "direct_upload_unavailable", "This DM website takes a file's bytes itself.", "Send the file with POST /api/uploads.");
    proof = await UploadProof.issue(env, session.at);
    return json(200, await work({ settings, proof, query, operation, owner: session.acct.uuid, appId: env.appId }));
  } catch (error) {
    return failed(failureOf(error));
  } finally {
    await proof?.revoke();
  }
}

function uuidIn(query: URLSearchParams, name: string): string {
  const value = query.get(name)?.toLowerCase() ?? "";
  if (UUID.test(value)) return value;
  throw new UploadFailure(400, "invalid_upload", `The request did not say which upload it is about (${name}).`, "Reload the page, then send the file again.");
}

export const POST = (request: NextRequest) =>
  step(request, async ({ settings, proof, query, operation }) => {
    const name = cleanFileName(query.get("name"));
    if (!name) throw new UploadFailure(422, "invalid_name", "The upload needs the file's name.", "Choose the file again.");
    const declared = declaredManifest(query, settings);
    if (declared instanceof UploadFailure) throw declared;
    const contentType = contentTypeFor(request.headers.get("content-type"), name);
    return { type: "upload.direct", data: { ...(await reserveDirect(settings, proof, operation, storedName(name), contentType, declared)), name, content_type: contentType } };
  });

export const PUT = (request: NextRequest) =>
  step(request, async ({ settings, proof, query, operation, owner, appId }) => {
    const uploadId = uuidIn(query, "upload");
    return { type: "upload", data: await finishDirect(settings, proof, uploadId, { operation, name: query.get("name") ?? "", owner, appId }) };
  });

export const DELETE = (request: NextRequest) =>
  step(request, async ({ settings, proof, operation }) => ({ type: "upload.cancel", data: { state: (await cancelReservation(settings, proof, operation)) ? "cancelled" : "stopped" } }));
